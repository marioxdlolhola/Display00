//! display00d: daemon mínimo de Display00 (sin interfaz, ~2 MB de RAM).
//!
//! Funciones (cada una con su interruptor en `~/.config/display00/settings.json`):
//! - **Autoconfiguración**: al cambiar los monitores conectados, restaura el perfil de
//!   esa combinación o configura los nuevos a máxima resolución y refresco.
//! - **Modo tapa**: desactiva la pantalla interna al cerrar la tapa con un externo y
//!   bloquea la acción de tapa de logind para que nunca suspenda el equipo.
//!
//! Escucha los eventos de monitores de Hyprland, lee la tapa en ACPI cada segundo
//! (cada 2 s si el modo tapa está apagado) y recalcula todo cada 15 s como red de
//! seguridad. El modo tapa pide despertar al terminar su periodo de gracia o de espera
//! antes de bloquear. Sobrevive a reinicios de Hyprland.

use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::thread;
use std::time::{Duration, Instant, SystemTime};

use display00_core::clamshell::{Clamshell, log};
use display00_core::ipc::Hyprland;
use display00_core::lid::{self, Lid};
use display00_core::profiles::AutoConfig;
use display00_core::service;
use display00_core::settings::Settings;
use display00_core::update::{self, InstallKind};

const POLL: Duration = Duration::from_secs(1);
const POLL_IDLE: Duration = Duration::from_secs(2);
const FULL_CHECK: Duration = Duration::from_secs(15);
const AUTO_CHECK: Duration = Duration::from_secs(5);
const DEBOUNCE: Duration = Duration::from_millis(300);

/// Intervalo de lectura de la tapa: sin modo tapa o sin dispositivo de tapa, el lento.
fn poll_interval(lid_mode: bool, has_lid: bool) -> Duration {
    if lid_mode && has_lid { POLL } else { POLL_IDLE }
}

/// Limita el ruido del log: un mismo error se repite como mucho cada `REPEAT`.
#[derive(Default)]
struct ErrLog {
    last: Option<(String, Instant)>,
    fails: u32,
}

impl ErrLog {
    const REPEAT: Duration = Duration::from_secs(300);

    /// ¿Hay que escribir este resultado en el log? También cuenta los fallos seguidos.
    fn should_log(&mut self, r: &Result<(), String>, now: Instant) -> bool {
        let Err(e) = r else {
            self.fails = 0;
            self.last = None;
            return false;
        };
        self.fails = self.fails.saturating_add(1);
        let fresh = match &self.last {
            Some((m, t)) => m != e || now.saturating_duration_since(*t) >= Self::REPEAT,
            None => true,
        };
        if fresh {
            self.last = Some((e.clone(), now));
        }
        fresh
    }
}

/// Acota los bucles de recarga (`configreloaded` → acción → `configreloaded`): pasado el
/// límite en la ventana, se deja de reaccionar a las recargas (el ciclo normal sigue).
#[derive(Default)]
struct ReloadLimiter {
    seen: Vec<Instant>,
    warned: bool,
}

impl ReloadLimiter {
    const WINDOW: Duration = Duration::from_secs(30);
    const MAX: usize = 6;

    /// Registra una recarga; `true` si hay que reaccionar a ella.
    fn allow(&mut self, now: Instant) -> bool {
        self.seen
            .retain(|t| now.saturating_duration_since(*t) < Self::WINDOW);
        self.seen.push(now);
        let ok = self.seen.len() <= Self::MAX;
        if !ok && !self.warned {
            self.warned = true;
            log("demasiadas recargas de Hyprland seguidas: se ignoran las siguientes un rato");
        }
        if ok {
            self.warned = false;
        }
        ok
    }
}

enum Msg {
    Event,
    Reload,
    Closed,
}

/// Inhibidor de logind para la tapa. `cat` lee de una tubería nuestra: si el daemon muere
/// por cualquier motivo, la tubería se cierra, `cat` termina y el bloqueo se libera solo.
struct Inhibitor {
    child: Option<Child>,
    warned: bool,
}

const PR_SET_PDEATHSIG: std::ffi::c_int = 1;
const SIGTERM: std::ffi::c_ulong = 15;

unsafe extern "C" {
    fn prctl(option: std::ffi::c_int, ...) -> std::ffi::c_int;
}

/// Programas que piden un inhibidor a logind (systemd) o a elogind.
const INHIBIT_TOOLS: [&str; 2] = ["systemd-inhibit", "elogind-inhibit"];

impl Inhibitor {
    fn spawn() -> Option<Child> {
        use std::os::unix::process::CommandExt;
        INHIBIT_TOOLS.iter().find_map(|tool| {
            let mut cmd = Command::new(tool);
            // SAFETY: solo llama a prctl (async-signal-safe) entre fork y exec.
            unsafe {
                cmd.pre_exec(|| {
                    // Si el daemon muere (SIGTERM al reiniciar), el inhibidor muere con él.
                    prctl(PR_SET_PDEATHSIG, SIGTERM);
                    Ok(())
                });
            }
            cmd.args([
                "--what=handle-lid-switch",
                "--who=Display00",
                "--why=Display00 gestiona la tapa del portátil",
                "--mode=block",
                "cat",
            ])
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .ok()
        })
    }

    fn set(&mut self, on: bool) {
        if let Some(c) = self.child.as_mut()
            && matches!(c.try_wait(), Ok(Some(_)))
        {
            self.child = None; // murió: se vuelve a pedir si hace falta
        }
        match (on, self.child.is_some()) {
            (true, false) => match Self::spawn() {
                Some(c) => self.child = Some(c),
                None if !self.warned => {
                    self.warned = true;
                    log(
                        "aviso: no hay systemd-inhibit ni elogind-inhibit; la tapa no se bloquea en logind",
                    );
                }
                None => {}
            },
            (false, true) => {
                if let Some(mut c) = self.child.take() {
                    let _ = c.kill();
                    let _ = c.wait();
                }
            }
            _ => {}
        }
    }
}

struct Daemon {
    hypr: Hyprland,
    clamshell: Clamshell,
    auto: AutoConfig,
    auto_err: ErrLog,
    lid_err: ErrLog,
}

impl Daemon {
    fn step(&mut self, inhibitor: &mut Inhibitor) {
        let settings = Settings::load();
        let lid_closed = lid::state() == Some(Lid::Closed);

        self.auto.note_lid(lid_closed);
        if self.clamshell.next_wake().is_some() {
            self.auto.hold(); // periodo de gracia / espera del modo tapa en curso
        }
        if settings.auto_configure {
            // Con la tapa cerrada, la pantalla interna es cosa del modo tapa.
            let skip_internal = settings.lid_mode && lid_closed;
            let r = self.auto.tick(&self.hypr, skip_internal);
            if matches!(r, Ok(true)) {
                thread::sleep(DEBOUNCE); // dejar que Hyprland se asiente
            }
            let r = r.map(|_| ());
            if self.auto_err.should_log(&r, Instant::now())
                && let Err(e) = &r
            {
                log(&format!("error (autoconfiguración): {e}"));
            }
            for name in self.auto.take_unmirrored() {
                self.clamshell.note_unmirrored(&name);
            }
        }

        inhibitor.set(settings.lid_mode);
        let r = if settings.lid_mode {
            self.clamshell.tick()
        } else {
            self.clamshell.release()
        };
        if self.lid_err.should_log(&r, Instant::now())
            && let Err(e) = &r
        {
            log(&format!("error (modo tapa): {e}"));
        }
    }
}

fn event_msg(event: &str) -> Option<Msg> {
    let name = event.split(">>").next().unwrap_or("");
    if name == "configreloaded" {
        Some(Msg::Reload)
    } else if name.starts_with("monitoradded") || name.starts_with("monitorremoved") {
        Some(Msg::Event)
    } else {
        None
    }
}

fn wait_for_hyprland() -> Hyprland {
    let mut warned = false;
    loop {
        match Hyprland::discover() {
            Ok(h) => return h,
            Err(e) => {
                if !warned {
                    log(&format!("esperando a Hyprland: {e}"));
                    warned = true;
                }
                thread::sleep(Duration::from_secs(2));
            }
        }
    }
}

fn run_session(hypr: Hyprland, inhibitor: &mut Inhibitor) {
    log(&format!("conectado a Hyprland {}", hypr.signature));
    let events = match hypr.events() {
        Ok(ev) => ev,
        Err(e) => {
            log(&e);
            thread::sleep(Duration::from_secs(2));
            return;
        }
    };
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        for line in events {
            if let Some(m) = event_msg(&line)
                && tx.send(m).is_err()
            {
                return;
            }
        }
        let _ = tx.send(Msg::Closed);
    });

    let mut d = Daemon {
        clamshell: Clamshell::new(hypr.clone()),
        auto: AutoConfig::default(),
        auto_err: ErrLog::default(),
        lid_err: ErrLog::default(),
        hypr,
    };
    let has_lid = lid::available();
    d.step(inhibitor);
    let mut last_full = Instant::now();
    let mut reloads = ReloadLimiter::default();
    // Segunda comprobación poco después de una reanudación (Hyprland reenciende salidas).
    let mut recheck: Option<Instant> = None;

    loop {
        let settings = Settings::load();
        let failing = d.auto_err.fails > 0 || d.lid_err.fails > 0;
        let poll = if failing {
            POLL_IDLE // Hyprland no responde: no insistir cada segundo
        } else {
            poll_interval(settings.lid_mode, has_lid)
        };
        let full_check = if !settings.auto_configure {
            FULL_CHECK
        } else if d.auto.busy() {
            Duration::from_secs(2) // aprendiendo: vigilar de cerca hasta confirmar
        } else {
            AUTO_CHECK
        };
        let wait = [d.clamshell.next_wake(), recheck]
            .into_iter()
            .flatten()
            .min()
            .map_or(poll, |t| {
                t.saturating_duration_since(Instant::now()).min(poll)
            });
        // Reloj de pared: salta al reanudar de una suspensión (el monotónico no avanza).
        let last_wall = SystemTime::now();
        let received = rx.recv_timeout(wait);
        let resumed = last_wall
            .elapsed()
            .is_ok_and(|e| e > wait + Duration::from_secs(10));
        if resumed {
            log("reanudación detectada: se revisan las pantallas");
            recheck = Some(Instant::now() + Duration::from_secs(3));
        }
        match received {
            Ok(first @ (Msg::Event | Msg::Reload)) => {
                // Los docks y adaptadores generan ráfagas de eventos: agrupar.
                let mut reload = matches!(first, Msg::Reload);
                d.clamshell.note_outputs_event();
                let first_reload = reload;
                let mut react = reload && reloads.allow(Instant::now());
                if react && settings.lid_mode {
                    // Una recarga vuelve a declarar la interna activa: se corrige ya, antes
                    // de esperar al resto de eventos (con Lua el fichero generado ya la
                    // declara apagada y esto no se nota). Es idempotente.
                    let _ = d.clamshell.tick();
                }
                thread::sleep(DEBOUNCE);
                while let Ok(m) = rx.try_recv() {
                    match m {
                        Msg::Reload => reload = true,
                        Msg::Event => {}
                        Msg::Closed => {
                            log("Hyprland se ha cerrado");
                            return;
                        }
                    }
                    d.clamshell.note_outputs_event();
                }
                if reload && !first_reload {
                    react = reloads.allow(Instant::now());
                }
                if react && Settings::load().auto_configure {
                    // Una recarga resetea las reglas en vivo: reaplicar lo recordado.
                    d.auto.config_reloaded();
                }
                d.step(inhibitor);
                last_full = Instant::now();
            }
            Ok(Msg::Closed) | Err(RecvTimeoutError::Disconnected) => {
                log("Hyprland se ha cerrado");
                return;
            }
            Err(RecvTimeoutError::Timeout) => {
                let wake_due = d.clamshell.next_wake().is_some_and(|t| t <= Instant::now());
                let recheck_due = recheck.is_some_and(|t| t <= Instant::now());
                if recheck_due {
                    recheck = None;
                }
                if wake_due
                    || resumed
                    || recheck_due
                    || lid::state() != d.clamshell.last_lid()
                    || last_full.elapsed() >= full_check
                {
                    d.step(inhibitor);
                    last_full = Instant::now();
                }
            }
        }
    }
}

/// Identidad del ejecutable en disco: (inodo, mtime, tamaño).
fn exe_stamp(path: &Path) -> Option<(u64, i64, u64)> {
    use std::os::unix::fs::MetadataExt;
    let m = std::fs::metadata(path).ok()?;
    Some((m.ino(), m.mtime(), m.size()))
}

/// ¿Lo supervisa systemd con su propia unidad? (`INVOCATION_ID` se hereda también de
/// padres que no son nuestra unidad, p. ej. Hyprland lanzado como servicio: salir ahí
/// dejaría al daemon muerto.)
fn under_own_unit() -> bool {
    std::fs::read_to_string("/proc/self/cgroup").is_ok_and(|c| c.contains("display00d.service"))
}

/// Vigila cada minuto si el binario ha sido reemplazado (actualización) y reinicia:
/// saliendo (systemd lo relanza) o, sin systemd, reejecutándose a sí mismo.
fn watch_binary_replaced() {
    use std::os::unix::process::CommandExt;
    let Ok(link) = std::fs::read_link("/proc/self/exe") else {
        return;
    };
    let path = PathBuf::from(link.to_string_lossy().trim_end_matches(" (deleted)"));
    let stamp = exe_stamp(&path);
    thread::spawn(move || {
        loop {
            thread::sleep(Duration::from_secs(60));
            let deleted = std::fs::read_link("/proc/self/exe")
                .is_ok_and(|l| l.to_string_lossy().ends_with(" (deleted)"));
            if !deleted && exe_stamp(&path) == stamp {
                continue;
            }
            thread::sleep(Duration::from_secs(5)); // que termine de instalarse
            if exe_stamp(&path).is_none() {
                continue;
            }
            log("binario actualizado: reiniciando");
            if under_own_unit() {
                std::process::exit(0);
            }
            let err = Command::new(&path).args(std::env::args_os().skip(1)).exec();
            log(&format!("no se pudo reejecutar: {err}"));
            std::process::exit(0);
        }
    });
}

/// Cada cuánto despierta el vigilante (barato: sin red salvo que toque).
const UPDATE_TICK: u64 = 300;
const UPDATE_FIRST: u64 = 120;
const UPDATE_RESUME: u64 = 60;
const UPDATE_EVERY: u64 = 3600;
const UPDATE_RETRY: u64 = 600;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum CheckOutcome {
    Ok,
    Failed,
}

/// Planificador de comprobaciones basado en el reloj de pared: la suspensión y los
/// reinicios del servicio no retrasan la próxima consulta.
#[derive(Debug)]
struct UpdateSchedule {
    next_at: u64,
    last_tick: u64,
    errors: u32,
}

impl UpdateSchedule {
    fn new(now: u64, last_check: Option<u64>) -> Self {
        let by_state = last_check
            .filter(|&t| t <= now)
            .map_or(0, |t| t + UPDATE_EVERY);
        Self {
            next_at: (now + UPDATE_FIRST).max(by_state),
            last_tick: now,
            errors: 0,
        }
    }

    /// ¿Toca consultar ahora? Si el reloj saltó mucho más de lo dormido (suspensión),
    /// se adelanta la consulta para tras la reconexión.
    fn due(&mut self, now: u64) -> bool {
        let resumed = now > self.last_tick + 2 * UPDATE_TICK;
        self.last_tick = now;
        if resumed {
            self.next_at = self.next_at.min(now + UPDATE_RESUME);
        }
        // Reloj retrasado más de una hora respecto a lo previsto: replanificar.
        if self.next_at > now + 2 * UPDATE_EVERY {
            self.next_at = now + UPDATE_EVERY;
        }
        now >= self.next_at
    }

    /// Registra el resultado: 1 h si fue bien; si falló, 10 min con retroceso hasta 1 h.
    fn done(&mut self, now: u64, outcome: CheckOutcome) {
        let wait = match outcome {
            CheckOutcome::Ok => {
                self.errors = 0;
                UPDATE_EVERY
            }
            CheckOutcome::Failed => {
                self.errors = self.errors.saturating_add(1);
                (UPDATE_RETRY << (self.errors - 1).min(3)).min(UPDATE_EVERY)
            }
        };
        self.next_at = now + wait;
        // Lo que durara la consulta (descarga) no es una suspensión.
        self.last_tick = now;
    }
}

fn wall_now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// Comprueba actualizaciones del AppImage / instalación local (en silencio).
fn watch_updates() {
    thread::spawn(|| {
        let mut sched =
            UpdateSchedule::new(wall_now(), update::cached().and_then(|c| c.last_check));
        let mut last_msg: Option<String> = None;
        let mut installed: Option<String> = None;
        loop {
            thread::sleep(Duration::from_secs(UPDATE_TICK));
            let now = wall_now();
            if sched.due(now) {
                let outcome = if Settings::load().auto_update {
                    auto_update_once(&mut last_msg, &mut installed)
                } else {
                    CheckOutcome::Ok
                };
                sched.done(wall_now(), outcome);
            }
        }
    });
}

/// Registra `msg` solo si cambia respecto a la última vez.
fn log_changed(last: &mut Option<String>, msg: String) {
    if last.as_deref() != Some(&msg) {
        log(&msg);
        *last = Some(msg);
    }
}

/// `installed`: versión ya instalada por este proceso; si el reinicio no llegó a
/// producirse, no se vuelve a descargar cada hora.
fn auto_update_once(last_msg: &mut Option<String>, installed: &mut Option<String>) -> CheckOutcome {
    let kind = update::detect_install_kind();
    let silent =
        kind == InstallKind::AppImage || (kind == InstallKind::Local && !update::local_is_system());
    if !silent {
        return CheckOutcome::Ok;
    }
    match update::check_now() {
        Ok(st) if st.error.is_some() => {
            let e = st.error.unwrap_or_default();
            log_changed(last_msg, format!("error al buscar actualizaciones: {e}"));
            CheckOutcome::Failed
        }
        Ok(st) if st.available => {
            let v = st.latest.clone().unwrap_or_default();
            if installed.as_deref() == Some(&v) {
                return CheckOutcome::Ok;
            }
            log(&format!(
                "[Display00] nueva versión {v} disponible, instalando…"
            ));
            *last_msg = None;
            match update::install(&st, false) {
                Ok(()) => {
                    log(&format!("[Display00] actualizado a v{v}"));
                    *installed = Some(v);
                    CheckOutcome::Ok
                }
                Err(e) if e == update::UP_TO_DATE => CheckOutcome::Ok,
                Err(e) => {
                    log(&format!("error al actualizar: {e}"));
                    CheckOutcome::Failed
                }
            }
        }
        Ok(st) => {
            log_changed(
                last_msg,
                format!(
                    "buscando actualizaciones: al día ({})",
                    st.latest.unwrap_or_else(|| update::CURRENT.into())
                ),
            );
            CheckOutcome::Ok
        }
        Err(e) => {
            log_changed(last_msg, format!("error al buscar actualizaciones: {e}"));
            CheckOutcome::Failed
        }
    }
}

/// Homes de `/etc/passwd` (uid 0 o >= 1000, shell de inicio de sesión y home existente).
fn passwd_homes(passwd: &str) -> Vec<PathBuf> {
    passwd
        .lines()
        .filter_map(|l| {
            let f: Vec<&str> = l.split(':').collect();
            let (home, shell) = (f.get(5)?, f.get(6)?.trim());
            let uid: u32 = f.get(2)?.parse().ok()?;
            let login = !shell.is_empty()
                && !["nologin", "false", "sync", "halt", "shutdown"]
                    .iter()
                    .any(|s| shell.ends_with(s));
            (login && (uid == 0 || uid >= 1000) && home.starts_with('/'))
                .then(|| PathBuf::from(home))
        })
        .filter(|h| h.is_dir())
        .collect()
}

/// Ajustes de usuario que el temporizador de root debe respetar: usuarios de
/// `/etc/passwd` (también `/var/home`, LDAP con home fuera de `/home`...), `/root` y `/home/*`.
fn user_settings_files() -> Vec<PathBuf> {
    let mut homes = vec![PathBuf::from("/root")];
    homes.extend(passwd_homes(
        &std::fs::read_to_string("/etc/passwd").unwrap_or_default(),
    ));
    if let Ok(rd) = std::fs::read_dir("/home") {
        homes.extend(rd.flatten().map(|e| e.path()));
    }
    homes.sort();
    homes.dedup();
    homes
        .into_iter()
        .map(|h| h.join(".config/display00/settings.json"))
        .collect()
}

/// `true` si algún ajuste de usuario tiene `"autoUpdate": false`.
fn auto_update_disabled<I: IntoIterator<Item = String>>(settings_json: I) -> bool {
    settings_json.into_iter().any(|s| {
        serde_json::from_str::<serde_json::Value>(&s)
            .ok()
            .and_then(|v| v.get("autoUpdate").and_then(|b| b.as_bool()))
            == Some(false)
    })
}

/// `--system-update`: lo ejecuta el temporizador de systemd como root (paquetes deb/rpm).
fn system_update() -> i32 {
    let kind = update::detect_install_kind();
    if !matches!(kind, InstallKind::Deb | InstallKind::Rpm) {
        println!("Display00: instalación {kind:?}, nada que hacer");
        return 0;
    }
    let files = user_settings_files();
    if auto_update_disabled(files.iter().filter_map(|p| std::fs::read_to_string(p).ok())) {
        println!("Display00: autoUpdate desactivado por algún usuario, se omite la actualización");
        return 0;
    }
    match update::check_now() {
        Ok(st) if st.error.is_some() => {
            println!("Display00: {}", st.error.unwrap_or_default());
            1
        }
        Ok(st) if st.available => {
            println!(
                "Display00: actualizando de {} a {}",
                st.current,
                st.latest.as_deref().unwrap_or("?")
            );
            match update::install(&st, false) {
                Ok(()) => {
                    println!("Display00: actualizado");
                    0
                }
                Err(e) => {
                    println!("Display00: error: {e}");
                    1
                }
            }
        }
        Ok(st) => {
            println!("Display00: al día ({})", st.current);
            0
        }
        Err(e) => {
            println!("Display00: error: {e}");
            1
        }
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let has = |a: &str| args.iter().any(|x| x == a);
    if has("--version") {
        println!("display00d {}", env!("CARGO_PKG_VERSION"));
        return;
    }
    if has("--check-update") {
        match update::check_now() {
            Ok(st) => println!("{}", serde_json::to_string(&st).unwrap_or_default()),
            Err(e) => {
                eprintln!("{e}");
                std::process::exit(1);
            }
        }
        return;
    }
    if has("--system-update") {
        std::process::exit(system_update());
    }
    service::write_pid_file();
    watch_binary_replaced();
    watch_updates();
    let mut inhibitor = Inhibitor {
        child: None,
        warned: false,
    };
    loop {
        run_session(wait_for_hyprland(), &mut inhibitor);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn planificador_primera_consulta_y_estado() {
        assert_eq!(UpdateSchedule::new(1000, None).next_at, 1000 + UPDATE_FIRST);
        // Consulta reciente guardada: espera a que cumpla la hora.
        assert_eq!(
            UpdateSchedule::new(1000, Some(900)).next_at,
            900 + UPDATE_EVERY
        );
        // Marca en el futuro o antigua: primera consulta normal.
        assert_eq!(
            UpdateSchedule::new(1000, Some(5000)).next_at,
            1000 + UPDATE_FIRST
        );
        assert_eq!(
            UpdateSchedule::new(100_000, Some(10)).next_at,
            100_000 + UPDATE_FIRST
        );
    }

    #[test]
    fn planificador_intervalos_y_retroceso() {
        let mut s = UpdateSchedule::new(0, None);
        assert!(!s.due(UPDATE_TICK - 200));
        assert!(s.due(UPDATE_TICK));
        s.done(UPDATE_TICK, CheckOutcome::Ok);
        assert_eq!(s.next_at, UPDATE_TICK + UPDATE_EVERY);
        let t = 10_000;
        let waits: Vec<u64> = (0..6)
            .map(|_| {
                s.done(t, CheckOutcome::Failed);
                s.next_at - t
            })
            .collect();
        assert_eq!(waits, [600, 1200, 2400, 3600, 3600, 3600]);
        s.done(t, CheckOutcome::Ok);
        s.done(t, CheckOutcome::Failed);
        assert_eq!(s.next_at - t, UPDATE_RETRY);
    }

    #[test]
    fn planificador_detecta_reanudacion() {
        let mut s = UpdateSchedule::new(0, None);
        s.done(0, CheckOutcome::Ok);
        assert!(!s.due(UPDATE_TICK));
        // Suspensión de 40 min: el reloj salta; consulta en ~1 min, no en 20.
        let wake = UPDATE_TICK + 2400;
        assert!(!s.due(wake));
        assert_eq!(s.next_at, wake + UPDATE_RESUME);
        assert!(s.due(wake + UPDATE_RESUME));
    }

    #[test]
    fn consulta_larga_no_cuenta_como_suspension() {
        let mut s = UpdateSchedule::new(0, None);
        assert!(s.due(UPDATE_TICK));
        // La consulta tardó 900 s; al terminar, el siguiente despertar no es una reanudación.
        s.done(UPDATE_TICK + 900, CheckOutcome::Failed);
        let next = s.next_at;
        assert!(!s.due(UPDATE_TICK + 900 + UPDATE_TICK));
        assert_eq!(s.next_at, next);
    }

    #[test]
    fn planificador_reloj_atrasado() {
        let mut s = UpdateSchedule::new(1_000_000, None);
        s.next_at = 1_000_000 + 10 * UPDATE_EVERY;
        assert!(!s.due(1_000_000 + UPDATE_TICK));
        assert_eq!(s.next_at, 1_000_000 + UPDATE_TICK + UPDATE_EVERY);
    }

    #[test]
    fn auto_update_desactivado_por_cualquier_usuario() {
        let on = r#"{"autoUpdate": true}"#.to_string();
        let off = r#"{"lidMode":true,"autoUpdate": false}"#.to_string();
        let none = "{}".to_string();
        assert!(!auto_update_disabled(Vec::<String>::new()));
        assert!(!auto_update_disabled(vec![
            on.clone(),
            none.clone(),
            "basura".into()
        ]));
        assert!(auto_update_disabled(vec![on, off]));
    }

    #[test]
    fn las_recargas_en_bucle_se_acotan() {
        let mut l = ReloadLimiter::default();
        let t = Instant::now();
        for i in 0..ReloadLimiter::MAX {
            assert!(l.allow(t + Duration::from_millis(i as u64)), "{i}");
        }
        assert!(!l.allow(t + Duration::from_secs(1)));
        // Pasada la ventana vuelve a reaccionar.
        assert!(l.allow(t + ReloadLimiter::WINDOW + Duration::from_secs(5)));
    }

    #[test]
    fn sin_tapa_o_sin_modo_tapa_se_sondea_despacio() {
        assert_eq!(poll_interval(true, true), POLL);
        assert_eq!(poll_interval(true, false), POLL_IDLE);
        assert_eq!(poll_interval(false, true), POLL_IDLE);
    }

    #[test]
    fn el_mismo_error_no_se_repite_en_el_log() {
        let mut l = ErrLog::default();
        let t = Instant::now();
        let e: Result<(), String> = Err("x".into());
        assert!(l.should_log(&e, t));
        assert!(!l.should_log(&e, t + Duration::from_secs(10)));
        assert!(l.should_log(&Err("y".into()), t + Duration::from_secs(11)));
        assert!(l.should_log(&Err("y".into()), t + Duration::from_secs(400)));
        assert_eq!(l.fails, 4);
        assert!(!l.should_log(&Ok(()), t));
        assert_eq!(l.fails, 0);
        assert!(l.should_log(&e, t));
    }
}
