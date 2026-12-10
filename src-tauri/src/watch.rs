//! Vigilancia en tiempo real: avisa a la interfaz cuando cambian los monitores o la tapa.
//!
//! Los eventos de Hyprland despiertan la comprobación al instante; además se comprueba
//! cada `POLL` (lectura por socket, sin lanzar procesos) para captar también cambios que
//! Hyprland no anuncia con eventos (modo, escala, DPMS...).

use std::sync::mpsc::{self, RecvTimeoutError};
use std::thread;
use std::time::Duration;

use display00_core::ipc::Hyprland;
use display00_core::lid;
use tauri::{AppHandle, Emitter};

const POLL: Duration = Duration::from_millis(700);

pub fn spawn(app: AppHandle) {
    let (tx, rx) = mpsc::channel::<()>();

    // Hilo de eventos de Hyprland (se reconecta si Hyprland se reinicia).
    thread::spawn(move || {
        loop {
            if let Ok(events) = Hyprland::discover().and_then(|h| h.events()) {
                for line in events {
                    if line.starts_with("monitor") || line.starts_with("configreloaded") {
                        if tx.send(()).is_err() {
                            return;
                        }
                    }
                }
            }
            thread::sleep(Duration::from_secs(2));
        }
    });

    thread::spawn(move || {
        let mut last_monitors: Option<String> = None;
        let mut last_lid = lid::state();
        loop {
            match rx.recv_timeout(POLL) {
                Ok(()) => {
                    // Agrupar ráfagas de eventos.
                    thread::sleep(Duration::from_millis(120));
                    while rx.try_recv().is_ok() {}
                }
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => {}
            }

            let lid_now = lid::state();
            if lid_now != last_lid {
                last_lid = lid_now;
                let _ = app.emit("lid-changed", ());
            }

            let Ok(monitors) = crate::physical_monitors() else {
                continue;
            };
            let Ok(json) = serde_json::to_string(&monitors) else {
                continue;
            };
            if last_monitors.as_ref() != Some(&json) {
                last_monitors = Some(json);
                let _ = app.emit("monitors-changed", monitors);
            }
        }
    });
}
