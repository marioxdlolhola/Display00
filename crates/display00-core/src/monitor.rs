use serde::{Deserialize, Serialize};

/// Monitor tal como lo describe Hyprland (`j/monitors all`), con los campos que usamos.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Monitor {
    pub id: i64,
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub make: String,
    #[serde(default)]
    pub model: String,
    #[serde(default)]
    pub serial: String,
    pub width: u32,
    pub height: u32,
    pub refresh_rate: f64,
    pub x: i32,
    pub y: i32,
    pub scale: f64,
    #[serde(default)]
    pub transform: u8,
    #[serde(default)]
    pub focused: bool,
    #[serde(default)]
    pub disabled: bool,
    #[serde(default = "yes")]
    pub dpms_status: bool,
    #[serde(default)]
    pub vrr: bool,
    #[serde(default)]
    pub available_modes: Vec<String>,
    #[serde(default)]
    pub mirror_of: String,
    /// Pantalla que duplica (nombre del conector, p. ej. `eDP-1`). Hyprland informa del
    /// origen por id en `mirrorOf`; `ipc` lo traduce a nombre.
    #[serde(default)]
    pub mirror: Option<String>,
}

fn yes() -> bool {
    true
}

impl Monitor {
    /// Pantalla integrada del portátil (eDP, LVDS o DSI).
    pub fn is_internal(&self) -> bool {
        ["eDP", "LVDS", "DSI"]
            .iter()
            .any(|p| self.name.starts_with(p))
    }

    /// Salidas virtuales que Hyprland crea cuando no hay ninguna física.
    /// Salidas virtuales (headless, fallback, escritorio remoto...): no tienen conector
    /// físico en `/sys/class/drm`.
    pub fn is_virtual(&self) -> bool {
        self.name.starts_with("HEADLESS")
            || self.name.starts_with("FALLBACK")
            // En los tests no se consulta el hardware de la máquina.
            || (!cfg!(test) && !connector_exists(&self.name))
    }

    /// Identificador estable para reglas de monitor (como nwg-displays): `desc:<descripción>`.
    pub fn output_id(&self) -> String {
        if self.description.is_empty() {
            self.name.clone()
        } else {
            format!("desc:{}", self.description)
        }
    }

    pub fn mode(&self) -> String {
        format!("{}x{}@{:.2}", self.width, self.height, self.refresh_rate)
    }
}

/// ¿Existe un conector DRM físico con este nombre (`/sys/class/drm/cardN-<nombre>`)?
/// Si no se puede leer sysfs, se asume que sí (mejor no ignorar un monitor real).
fn connector_exists(name: &str) -> bool {
    // Solo para tests de integración: no consultar el hardware de la máquina.
    if std::env::var_os("DISPLAY00_ASSUME_CONNECTORS").is_some() {
        return true;
    }
    let Ok(dir) = std::fs::read_dir("/sys/class/drm") else {
        return true;
    };
    dir.flatten().any(|e| {
        e.file_name()
            .to_str()
            .and_then(|f| f.split_once('-'))
            .is_some_and(|(card, conn)| card.starts_with("card") && conn == name)
    })
}
