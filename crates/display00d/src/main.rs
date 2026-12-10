//! display00d: daemon mínimo que aplica el modo tapa en Hyprland.
//!
//! - Escucha los eventos de monitores de Hyprland (socket2).
//! - Lee la tapa en ACPI cada segundo (lectura de un fichero, coste despreciable).
//! - Recalcula el estado completo cada 5 s como red de seguridad.
//! - Mientras corre, bloquea la acción de tapa de logind para que cerrar la tapa nunca
//!   suspenda ni apague el equipo.
//! - Sobrevive a reinicios de Hyprland: si el socket se cierra, espera a la nueva instancia.

use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::thread;
use std::time::{Duration, Instant};

use display00_core::clamshell::{Clamshell, log};
use display00_core::ipc::Hyprland;
use display00_core::lid;

const POLL: Duration = Duration::from_secs(1);
const FULL_CHECK: Duration = Duration::from_secs(5);
const DEBOUNCE: Duration = Duration::from_millis(300);

enum Msg {
    Event,
    Closed,
}

/// Inhibidor de logind para la tapa. `cat` lee de una tubería nuestra: si el daemon muere
/// por cualquier motivo, la tubería se cierra, `cat` termina y el bloqueo se libera solo.
fn inhibit_lid() -> Option<Child> {
    let child = Command::new("systemd-inhibit")
        .args([
            "--what=handle-lid-switch",
            "--who=Display00",
            "--why=Display00 gestiona la tapa del portátil",
            "--mode=block",
            "cat",
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .spawn();
    match child {
        Ok(c) => Some(c),
        Err(e) => {
            log(&format!(
                "aviso: no se pudo bloquear la acción de tapa de logind: {e}"
            ));
            None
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

fn run_session(hypr: Hyprland) {
    log(&format!("conectado a Hyprland {}", hypr.signature));
    let (tx, rx) = mpsc::channel();

    let events = match hypr.events() {
        Ok(ev) => ev,
        Err(e) => {
            log(&e);
            thread::sleep(Duration::from_secs(2));
            return;
        }
    };
    thread::spawn(move || {
        for line in events {
            if is_relevant(&line) && tx.send(Msg::Event).is_err() {
                return;
            }
        }
        let _ = tx.send(Msg::Closed);
    });

    let mut cs = Clamshell::new(hypr);
    let report = |r: Result<(), String>| {
        if let Err(e) = r {
            log(&format!("error: {e}"));
        }
    };
    report(cs.tick());
    let mut last_full = Instant::now();

    loop {
        match rx.recv_timeout(POLL) {
            Ok(Msg::Event) => {
                // Los docks y adaptadores generan ráfagas de eventos: agrupar.
                thread::sleep(DEBOUNCE);
                while let Ok(Msg::Event) = rx.try_recv() {}
                report(cs.tick());
                last_full = Instant::now();
            }
            Ok(Msg::Closed) | Err(RecvTimeoutError::Disconnected) => {
                log("Hyprland se ha cerrado");
                return;
            }
            Err(RecvTimeoutError::Timeout) => {
                if lid::state() != cs.last_lid() || last_full.elapsed() >= FULL_CHECK {
                    report(cs.tick());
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
    let mut inhibitor = inhibit_lid();
    loop {
        run_session(wait_for_hyprland());
        // Si el inhibidor murió por lo que sea, volver a pedirlo.
        if inhibitor
            .as_mut()
            .is_none_or(|c| matches!(c.try_wait(), Ok(Some(_))))
        {
            inhibitor = inhibit_lid();
        }
    }
}
