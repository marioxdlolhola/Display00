use display00_core::ipc::Hyprland;
use display00_core::settings::Settings;
use display00_core::{Monitor, config, lid, service};
use serde::Serialize;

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

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![
            get_monitors,
            preview_config,
            lid_status,
            set_lid_mode,
            get_settings,
            save_settings
        ])
        .run(tauri::generate_context!())
        .expect("error al iniciar Display00");
}
