//! Ajustes de Display00 (`~/.config/display00/settings.json`), compartidos entre la app
//! y el daemon. El daemon los relee cuando los necesita, así que los cambios se aplican
//! sin reiniciarlo.

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    /// Modo tapa: desactivar la pantalla interna al cerrar la tapa con un externo.
    pub lid_mode: bool,
    /// Recordar la configuración de cada monitor y aplicar la mejor a los nuevos.
    pub auto_configure: bool,
    /// Bloquear la sesión al cerrar la tapa sin monitor externo (o si este desaparece
    /// con la tapa cerrada).
    pub lock_on_lid_close: bool,
    /// Comando de bloqueo (se ejecuta con `sh -c`).
    pub lock_command: String,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            lid_mode: false,
            auto_configure: true,
            lock_on_lid_close: true,
            lock_command: "loginctl lock-session".into(),
        }
    }
}

fn path() -> PathBuf {
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
        .unwrap_or_default();
    base.join("display00").join("settings.json")
}

impl Settings {
    /// ¿Hace falta el daemon?
    pub fn needs_daemon(&self) -> bool {
        self.lid_mode || self.auto_configure
    }

    pub fn load() -> Self {
        std::fs::read_to_string(path())
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    pub fn save(&self) -> Result<(), String> {
        let p = path();
        std::fs::create_dir_all(p.parent().unwrap()).map_err(|e| e.to_string())?;
        let json = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        std::fs::write(p, json).map_err(|e| e.to_string())
    }
}
