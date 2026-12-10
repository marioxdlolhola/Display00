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

const POLL: Duration = Duration::from_secs(1);
const POLL_IDLE: Duration = Duration::from_secs(2);
const FULL_CHECK: Duration = Duration::from_secs(15);
const DEBOUNCE: Duration = Duration::from_millis(300);

enum Msg {
    Event,
    Closed,
}

/// Inhibidor de logind para la tapa. `cat` lee de una tubería nuestra: si el daemon muere
/// por cualquier motivo, la tubería se cierra, `cat` termina y el bloqueo se libera solo.
struct Inhibitor {
    child: Option<Child>,
    warned: bool,
}

/// Programas que piden un inhibidor a logind (systemd) o a elogind.
const INHIBIT_TOOLS: [&str; 2] = ["systemd-inhibit", "elogind-inhibit"];

impl Inhibitor {
    fn spawn() -> Option<Child> {
        INHIBIT_TOOLS.iter().find_map(|tool| {
            Command::new(tool)
                .args([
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

fn is_relevant(event: &str) -> bool {
    let name = event.split(">>").next().unwrap_or("");
    name.starts_with("monitoradded")
        || name.starts_with("monitorremoved")
        || name == "configreloaded"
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
            if is_relevant(&line) && tx.send(Msg::Event).is_err() {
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
        let poll = if Settings::load().lid_mode {
            POLL
        } else {
            POLL_IDLE
        };
        let wait = d.clamshell.next_wake().map_or(poll, |t| {
            t.saturating_duration_since(Instant::now()).min(poll)
        });
        match rx.recv_timeout(wait) {
            Ok(Msg::Event) => {
                // Los docks y adaptadores generan ráfagas de eventos: agrupar.
                d.clamshell.note_outputs_event();
                thread::sleep(DEBOUNCE);
                while let Ok(Msg::Event) = rx.try_recv() {
                    d.clamshell.note_outputs_event();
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
                    || last_full.elapsed() >= FULL_CHECK
                {
                    d.step(inhibitor);
                    last_full = Instant::now();
                }
            }
        }
    }
}

fn main() {
    if std::env::args().any(|a| a == "--version") {
        println!("display00d {}", env!("CARGO_PKG_VERSION"));
        return;
    }
    service::write_pid_file();
    let mut inhibitor = Inhibitor {
        child: None,
        warned: false,
    };
    loop {
        run_session(wait_for_hyprland(), &mut inhibitor);
    }
}
