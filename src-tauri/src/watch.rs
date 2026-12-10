//! Vigilancia en tiempo real: avisa a la interfaz cuando cambian los monitores o la tapa.
//!
//! Los eventos de Hyprland despiertan la comprobación al instante. La tapa no genera
//! eventos, así que se lee cada `LID_POLL` (un fichero de /proc, casi gratis). Además hay
//! una comprobación completa cada `FALLBACK` por socket (sin lanzar procesos) para captar
//! cambios que Hyprland no anuncia (modo, escala, DPMS...).

use std::sync::mpsc::{self, RecvTimeoutError};
use std::thread;
use std::time::{Duration, Instant};

use display00_core::ipc::Hyprland;
use display00_core::lid;
use tauri::{AppHandle, Emitter};

const LID_POLL: Duration = Duration::from_secs(1);
const FALLBACK: Duration = Duration::from_secs(5);

pub fn spawn(app: AppHandle) {
    let (tx, rx) = mpsc::channel::<()>();

    // Hilo de eventos de Hyprland (se reconecta si Hyprland se reinicia).
    thread::spawn(move || {
        loop {
            if let Ok(events) = Hyprland::discover().and_then(|h| h.events()) {
                for line in events {
                    if (line.starts_with("monitor") || line.starts_with("configreloaded"))
                        && tx.send(()).is_err()
                    {
                        return;
                    }
                }
            }
            thread::sleep(Duration::from_secs(2));
        }
    });

    thread::spawn(move || {
        let mut hypr: Option<Hyprland> = None;
        let mut last_monitors: Option<String> = None;
        let mut last_lid = lid::state();
        let mut last_check = Instant::now() - FALLBACK;
        loop {
            let mut event = false;
            match rx.recv_timeout(LID_POLL) {
                Ok(()) => {
                    event = true;
                    // Agrupar ráfagas de eventos.
                    thread::sleep(Duration::from_millis(120));
                    while rx.try_recv().is_ok() {}
                }
                Err(RecvTimeoutError::Timeout) => {}
                // El hilo de eventos nunca termina salvo error: seguir solo con el sondeo.
                Err(RecvTimeoutError::Disconnected) => thread::sleep(LID_POLL),
            }

            let lid_now = lid::state();
            if lid_now != last_lid {
                last_lid = lid_now;
                let _ = app.emit("lid-changed", ());
            }

            if !event && last_check.elapsed() < FALLBACK {
                continue;
            }
            last_check = Instant::now();

            // Se reutiliza la instancia hasta que falle (Hyprland reiniciado).
            let monitors = match hypr.as_ref().map(crate::physical_monitors_of) {
                Some(Ok(m)) => m,
                _ => match Hyprland::discover().and_then(|h| {
                    let m = crate::physical_monitors_of(&h)?;
                    hypr = Some(h);
                    Ok(m)
                }) {
                    Ok(m) => m,
                    Err(_) => {
                        // Al volver Hyprland se reenvía el estado aunque no haya cambiado,
                        // para que la interfaz salga de la pantalla "sin Hyprland".
                        hypr = None;
                        last_monitors = None;
                        continue;
                    }
                },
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
