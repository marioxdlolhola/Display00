mod hyprland;

use hyprland::Monitor;
use serde::Serialize;

#[derive(Serialize)]
struct ConfigPreview {
    lua: String,
    conf: String,
}

/// Devuelve los monitores detectados por Hyprland.
#[tauri::command]
fn get_monitors() -> Result<Vec<Monitor>, String> {
    hyprland::monitors()
}

/// Genera (sin escribir nada) la configuración para la disposición indicada.
#[tauri::command]
fn preview_config(monitors: Vec<Monitor>) -> ConfigPreview {
    ConfigPreview {
        lua: hyprland::to_lua(&monitors),
        conf: hyprland::to_conf(&monitors),
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![get_monitors, preview_config])
        .run(tauri::generate_context!())
        .expect("error al iniciar Display00");
}
