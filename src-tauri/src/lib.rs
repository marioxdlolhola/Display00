use display00_core::ipc::Hyprland;
use display00_core::settings::Settings;
use display00_core::{Monitor, config, lid, service};
use serde::Serialize;
use std::sync::Mutex;
use tauri::{AppHandle, Emitter, Manager, State};

#[derive(Serialize)]
struct ConfigPreview {
    lua: String,
    conf: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct LidStatus {
    /// Nombre de la pantalla interna (p. ej. `eDP-1`), si la hay.
    internal: Option<String>,
    /// `open` / `closed`, o `null` si el equipo no tiene tapa.
    lid: Option<&'static str>,
    enabled: bool,
    active: bool,
    /// La configuración de Hyprland ya tiene binds de tapa que pueden interferir.
    conflict: bool,
}

/// Monitores detectados por Hyprland.
#[tauri::command]
async fn get_monitors() -> Result<Vec<Monitor>, String> {
    Hyprland::discover()?.monitors()
}

/// Genera (sin escribir nada) la configuración para la disposición indicada.
#[tauri::command]
fn preview_config(monitors: Vec<Monitor>) -> ConfigPreview {
    ConfigPreview {
        lua: config::to_lua(&monitors),
        conf: config::to_conf(&monitors),
    }
}

#[tauri::command]
async fn lid_status() -> Result<LidStatus, String> {
    let hypr = Hyprland::discover()?;
    let internal = hypr
        .monitors()?
        .into_iter()
        .find(|m| m.is_internal())
        .map(|m| m.name);
    let conflict = hypr
        .bind_keys()
        .map(|keys| keys.iter().any(|k| k.contains("Lid Switch")))
        .unwrap_or(false);
    Ok(LidStatus {
        internal,
        lid: lid::state().map(|l| match l {
            lid::Lid::Open => "open",
            lid::Lid::Closed => "closed",
        }),
        enabled: service::is_enabled(),
        active: service::is_active(),
        conflict,
    })
}

/// Activa o desactiva el modo tapa (instala/arranca o para el daemon).
#[tauri::command]
async fn set_lid_mode(enabled: bool) -> Result<LidStatus, String> {
    if enabled {
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        let daemon = exe.with_file_name("display00d");
        if !daemon.exists() {
            return Err(format!(
                "No se encuentra {}. Compílalo con: cargo build --release -p display00d",
                daemon.display()
            ));
        }
        service::enable(&daemon)?;
    } else {
        service::disable()?;
    }
    lid_status().await
}

#[tauri::command]
fn get_settings() -> Settings {
    Settings::load()
}

#[tauri::command]
fn save_settings(settings: Settings) -> Result<Settings, String> {
    settings.save()?;
    Ok(settings)
}

// ---------------------------------------------------------------------------
// Aplicar con confirmación (como Windows): si no se confirma en REVERT_SECS, el
// backend restaura la configuración anterior aunque la ventana no se vea.
// ---------------------------------------------------------------------------

const REVERT_SECS: u64 = 15;

#[derive(Default)]
struct Pending {
    id: u64,
    previous: Option<Vec<Monitor>>,
    applied: Option<Vec<Monitor>>,
}

type PendingState = Mutex<Pending>;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ApplyStarted {
    revert_in: u64,
}

#[tauri::command]
async fn apply_monitors(
    app: AppHandle,
    state: State<'_, PendingState>,
    monitors: Vec<Monitor>,
) -> Result<ApplyStarted, String> {
    let hypr = Hyprland::discover()?;
    let previous = hypr.monitors()?;
    config::apply(&hypr, &monitors)?;

    let id = {
        let mut p = state.lock().unwrap();
        // Si había otro cambio pendiente, se conserva su "anterior" original.
        let prev = p.previous.take().unwrap_or(previous);
        p.id += 1;
        p.previous = Some(prev);
        p.applied = Some(monitors);
        p.id
    };

    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_secs(REVERT_SECS));
        let state = app.state::<PendingState>();
        let mut p = state.lock().unwrap();
        if p.id != id {
            return; // confirmado, revertido o sustituido por otro cambio
        }
        if let Some(prev) = p.previous.take() {
            p.applied = None;
            let r = Hyprland::discover().and_then(|h| config::apply(&h, &prev));
            let _ = app.emit("apply-reverted", r.err());
        }
    });

    Ok(ApplyStarted {
        revert_in: REVERT_SECS,
    })
}

/// Confirma el cambio pendiente y lo guarda en disco. Devuelve la ruta del fichero.
#[tauri::command]
async fn confirm_apply(state: State<'_, PendingState>) -> Result<String, String> {
    let applied = {
        let mut p = state.lock().unwrap();
        p.id += 1;
        p.previous = None;
        p.applied.take()
    };
    let monitors = applied.ok_or("No hay cambios pendientes de confirmar")?;
    let path = config::save(&monitors)?;
    Ok(path.display().to_string())
}

/// Deshace el cambio pendiente ahora mismo.
#[tauri::command]
async fn revert_apply(state: State<'_, PendingState>) -> Result<(), String> {
    let prev = {
        let mut p = state.lock().unwrap();
        p.id += 1;
        p.applied = None;
        p.previous.take()
    };
    match prev {
        Some(prev) => config::apply(&Hyprland::discover()?, &prev),
        None => Ok(()),
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .manage(PendingState::default())
        .invoke_handler(tauri::generate_handler![
            get_monitors,
            preview_config,
            lid_status,
            set_lid_mode,
            get_settings,
            save_settings,
            apply_monitors,
            confirm_apply,
            revert_apply
        ])
        .run(tauri::generate_context!())
        .expect("error al iniciar Display00");
}
