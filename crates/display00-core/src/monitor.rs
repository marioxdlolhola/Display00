use serde::{Deserialize, Serialize};

/// Monitor tal como lo describe Hyprland (`j/monitors all`), con los campos que usamos.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Monitor {
    pub id: i64,
    pub name: String,
    #[serde(default, deserialize_with = "lenient_string")]
    pub description: String,
    #[serde(default, deserialize_with = "lenient_string")]
    pub make: String,
    #[serde(default, deserialize_with = "lenient_string")]
    pub model: String,
    #[serde(default, deserialize_with = "lenient_string")]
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
    #[serde(default, deserialize_with = "lenient_bool")]
    pub vrr: bool,
    #[serde(default)]
    pub available_modes: Vec<String>,
    #[serde(default, deserialize_with = "lenient_string")]
    pub mirror_of: String,
    /// Pantalla que duplica (nombre del conector, p. ej. `eDP-1`). Hyprland informa del
    /// origen por id en `mirrorOf`; `ipc` lo traduce a nombre.
    #[serde(default)]
    pub mirror: Option<String>,
}

fn yes() -> bool {
    true
}

/// Cadena que acepta `null` y números (p. ej. `mirrorOf` como id numérico).
fn lenient_string<'de, D: serde::Deserializer<'de>>(d: D) -> Result<String, D::Error> {
    Ok(match serde_json::Value::deserialize(d)? {
        serde_json::Value::String(s) => s,
        serde_json::Value::Null => String::new(),
        v => v.to_string(),
    })
}

/// Booleano que acepta `null` y números (versiones que informan `vrr` como 0/1/2).
fn lenient_bool<'de, D: serde::Deserializer<'de>>(d: D) -> Result<bool, D::Error> {
    Ok(match serde_json::Value::deserialize(d)? {
        serde_json::Value::Bool(b) => b,
        serde_json::Value::Number(n) => n.as_f64().is_some_and(|f| f != 0.0),
        _ => false,
    })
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
        // Las reglas clásicas separan por comas (y `--batch` por `;`): una descripción con
        // ellas no se puede expresar, así que se usa el nombre del conector.
        if self.description.is_empty() || self.description.contains([',', ';']) {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn json_tolerante() {
        let m: Monitor = serde_json::from_value(serde_json::json!({
            "id": 1, "name": "DP-1", "description": null, "width": 1, "height": 1,
            "refreshRate": 60.0, "x": 0, "y": 0, "scale": 1.0, "vrr": 1,
            "mirrorOf": 0, "campoNuevo": [1, 2]
        }))
        .unwrap();
        assert!(m.vrr);
        assert_eq!((m.description.as_str(), m.mirror_of.as_str()), ("", "0"));
    }
}
