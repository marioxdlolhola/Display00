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
use std::time::{Duration, Instant};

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
            match self.auto.tick(&self.hypr, skip_internal) {
                Ok(true) => thread::sleep(DEBOUNCE), // dejar que Hyprland se asiente
                Ok(false) => {}
                Err(e) => log(&format!("error (autoconfiguración): {e}")),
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
        if let Err(e) = r {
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
        hypr,
    };
    d.step(inhibitor);
    let mut last_full = Instant::now();

    loop {
        let settings = Settings::load();
        let poll = if settings.lid_mode { POLL } else { POLL_IDLE };
        let full_check = if !settings.auto_configure {
            FULL_CHECK
        } else if d.auto.busy() {
            Duration::from_secs(2) // aprendiendo: vigilar de cerca hasta confirmar
        } else {
            AUTO_CHECK
        };
        let wait = d.clamshell.next_wake().map_or(poll, |t| {
            t.saturating_duration_since(Instant::now()).min(poll)
        });
        match rx.recv_timeout(wait) {
            Ok(first @ (Msg::Event | Msg::Reload)) => {
                // Los docks y adaptadores generan ráfagas de eventos: agrupar.
                let mut reload = matches!(first, Msg::Reload);
                d.clamshell.note_outputs_event();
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
                if reload && Settings::load().auto_configure {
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
                if wake_due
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

/// Comprueba actualizaciones del AppImage / instalación local (en silencio).
fn watch_updates() {
    thread::spawn(|| {
        thread::sleep(Duration::from_secs(120));
        loop {
            if Settings::load().auto_update {
                auto_update_once();
            }
            thread::sleep(Duration::from_secs(6 * 3600));
        }
    });
}

fn auto_update_once() {
    let kind = update::detect_install_kind();
    let silent =
        kind == InstallKind::AppImage || (kind == InstallKind::Local && !update::local_is_system());
    if !silent {
        return;
    }
    match update::check() {
        Ok(st) if st.available => match update::install(&st, false) {
            Ok(()) => log(&format!(
                "[Display00] actualizado a v{}",
                st.latest.unwrap_or_default()
            )),
            Err(e) => log(&format!("error al actualizar: {e}")),
        },
        Ok(_) => {}
        Err(e) => log(&format!("error al buscar actualizaciones: {e}")),
    }
}

/// `--system-update`: lo ejecuta el temporizador de systemd como root (paquetes deb/rpm).
fn system_update() -> i32 {
    let kind = update::detect_install_kind();
    if !matches!(kind, InstallKind::Deb | InstallKind::Rpm) {
        println!("Display00: instalación {kind:?}, nada que hacer");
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
