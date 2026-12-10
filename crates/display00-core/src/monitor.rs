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
    pub fn is_virtual(&self) -> bool {
        self.name.starts_with("HEADLESS") || self.name.starts_with("FALLBACK")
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
