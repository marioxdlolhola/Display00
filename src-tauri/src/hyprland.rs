//! Acceso a Hyprland a través de `hyprctl`.

use serde::{Deserialize, Serialize};
use std::process::Command;

/// Monitor tal como lo devuelve `hyprctl monitors all -j` (solo los campos que usamos).
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawMonitor {
    id: i64,
    name: String,
    description: String,
    make: String,
    model: String,
    #[serde(default)]
    serial: String,
    width: u32,
    height: u32,
    refresh_rate: f64,
    x: i32,
    y: i32,
    scale: f64,
    transform: u8,
    focused: bool,
    #[serde(default)]
    disabled: bool,
    #[serde(default)]
    vrr: bool,
    #[serde(default)]
    available_modes: Vec<String>,
    #[serde(default)]
    mirror_of: String,
}

/// Modelo de monitor que se envía al frontend.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Monitor {
    pub id: i64,
    pub name: String,
    pub description: String,
    pub make: String,
    pub model: String,
    pub serial: String,
    pub width: u32,
    pub height: u32,
    pub refresh_rate: f64,
    pub x: i32,
    pub y: i32,
    pub scale: f64,
    pub transform: u8,
    pub focused: bool,
    pub disabled: bool,
    pub vrr: bool,
    pub available_modes: Vec<String>,
    pub mirror_of: Option<String>,
}

impl From<RawMonitor> for Monitor {
    fn from(r: RawMonitor) -> Self {
        Self {
            id: r.id,
            name: r.name,
            description: r.description,
            make: r.make,
            model: r.model,
            serial: r.serial,
            width: r.width,
            height: r.height,
            refresh_rate: r.refresh_rate,
            x: r.x,
            y: r.y,
            scale: r.scale,
            transform: r.transform,
            focused: r.focused,
            disabled: r.disabled,
            vrr: r.vrr,
            available_modes: r.available_modes,
            mirror_of: match r.mirror_of.as_str() {
                "" | "none" => None,
                _ => Some(r.mirror_of),
            },
        }
    }
}

fn hyprctl(args: &[&str]) -> Result<String, String> {
    let out = Command::new("hyprctl")
        .args(args)
        .output()
        .map_err(|e| format!("No se pudo ejecutar hyprctl: {e}"))?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

pub fn monitors() -> Result<Vec<Monitor>, String> {
    let json = hyprctl(&["monitors", "all", "-j"])?;
    let raw: Vec<RawMonitor> =
        serde_json::from_str(&json).map_err(|e| format!("JSON de hyprctl inválido: {e}"))?;
    Ok(raw.into_iter().map(Monitor::from).collect())
}

/// Identificador estable del monitor (como hace nwg-displays): `desc:<descripción>`.
fn output_id(m: &Monitor) -> String {
    if m.description.is_empty() {
        m.name.clone()
    } else {
        format!("desc:{}", m.description)
    }
}

fn mode(m: &Monitor) -> String {
    format!("{}x{}@{:.2}", m.width, m.height, m.refresh_rate)
}

/// Genera la configuración en formato Lua (Hyprland >= 0.55).
pub fn to_lua(monitors: &[Monitor]) -> String {
    let mut s = String::from("-- Generado por Display00\n\n");
    for m in monitors {
        s.push_str("hl.monitor({\n");
        s.push_str(&format!("    output = \"{}\",\n", output_id(m)));
        if m.disabled {
            s.push_str("    disabled = true\n");
        } else {
            s.push_str(&format!("    mode = \"{}\",\n", mode(m)));
            s.push_str(&format!("    position = \"{}x{}\",\n", m.x, m.y));
            s.push_str(&format!("    scale = {:.2},\n", m.scale));
            if m.transform != 0 {
                s.push_str(&format!("    transform = {},\n", m.transform));
            }
            s.push_str(&format!("    vrr = {}\n", u8::from(m.vrr)));
        }
        s.push_str("})\n");
    }
    s
}

/// Genera la configuración en formato clásico `hyprland.conf`.
pub fn to_conf(monitors: &[Monitor]) -> String {
    let mut s = String::from("# Generado por Display00\n\n");
    for m in monitors {
        if m.disabled {
            s.push_str(&format!("monitor={},disable\n", output_id(m)));
        } else {
            s.push_str(&format!(
                "monitor={},{},{}x{},{:.2},transform,{},vrr,{}\n",
                output_id(m),
                mode(m),
                m.x,
                m.y,
                m.scale,
                m.transform,
                u8::from(m.vrr)
            ));
        }
    }
    s
}
