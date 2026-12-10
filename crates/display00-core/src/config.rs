//! Generación, aplicación y guardado de la configuración de monitores.

use std::path::PathBuf;

use crate::clamshell;
use crate::ipc::Hyprland;
use crate::monitor::Monitor;

fn mode_or_preferred(m: &Monitor) -> String {
    crate::modes::output_mode(m)
}

/// Regla Lua de un monitor (Hyprland >= 0.55).
pub fn lua_rule(m: &Monitor) -> String {
    if m.disabled {
        return format!(
            "hl.monitor({{\n    output = {:?},\n    disabled = true\n}})\n",
            m.output_id()
        );
    }
    let mut s = format!(
        "hl.monitor({{\n    output = {:?},\n    mode = {:?},\n    position = \"{}x{}\",\n    scale = {},\n",
        m.output_id(),
        mode_or_preferred(m),
        m.x,
        m.y,
        trim_float(m.scale)
    );
    if m.transform != 0 {
        s.push_str(&format!("    transform = {},\n", m.transform));
    }
    if let Some(src) = &m.mirror {
        s.push_str(&format!("    mirror = {src:?},\n"));
    }
    s.push_str(&format!("    vrr = {}\n}})\n", u8::from(m.vrr)));
    s
}

/// Regla en formato clásico `hyprland.conf`.
pub fn conf_rule(m: &Monitor) -> String {
    if m.disabled {
        return format!("monitor={},disable\n", m.output_id());
    }
    let mirror = m
        .mirror
        .as_ref()
        .map(|src| format!(",mirror,{src}"))
        .unwrap_or_default();
    format!(
        "monitor={},{},{}x{},{},transform,{},vrr,{}{mirror}\n",
        m.output_id(),
        mode_or_preferred(m),
        m.x,
        m.y,
        trim_float(m.scale),
        m.transform,
        u8::from(m.vrr)
    )
}

fn trim_float(v: f64) -> String {
    let s = format!("{v:.3}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s.contains('.') {
        s.to_string()
    } else {
        format!("{s}.0")
    }
}

const HEADER_LUA: &str = "-- Generado por Display00. Se puede editar desde la app.\n\n";
const HEADER_CONF: &str = "# Generado por Display00. Se puede editar desde la app.\n\n";

pub fn to_lua(monitors: &[Monitor]) -> String {
    let mut s = String::from(HEADER_LUA);
    monitors.iter().for_each(|m| s.push_str(&lua_rule(m)));
    s
}

pub fn to_conf(monitors: &[Monitor]) -> String {
    let mut s = String::from(HEADER_CONF);
    monitors.iter().for_each(|m| s.push_str(&conf_rule(m)));
    s
}

// ---------------------------------------------------------------------------
// Aplicar en caliente
// ---------------------------------------------------------------------------

/// Aplica la disposición en Hyprland (no persiste: se pierde al recargar).
pub fn apply(hypr: &Hyprland, monitors: &[Monitor]) -> Result<(), String> {
    if monitors.iter().all(|m| m.disabled) {
        return Err("No se pueden desactivar todas las pantallas".into());
    }
    apply_partial(hypr, monitors)
}

/// Aplica solo los monitores indicados (el resto no se toca).
pub fn apply_partial(hypr: &Hyprland, monitors: &[Monitor]) -> Result<(), String> {
    if monitors.is_empty() {
        return Ok(());
    }
    // Primero los activos y después los que se desactivan, para que Hyprland nunca se
    // quede sin salidas a mitad del cambio.
    // Orden: pantallas normales, después las que duplican (su origen ya existe) y por
    // último las que se desactivan.
    let mut lua = String::new();
    for m in monitors
        .iter()
        .filter(|m| !m.disabled && m.mirror.is_none())
    {
        lua.push_str(&lua_rule(m));
    }
    for m in monitors
        .iter()
        .filter(|m| !m.disabled && m.mirror.is_some())
    {
        lua.push_str(&lua_rule(m));
    }
    for m in monitors.iter().filter(|m| m.disabled) {
        if !clamshell::is_held(m) {
            lua.push_str(&lua_rule(m));
        }
    }
    hypr.eval(&lua)
}

// ---------------------------------------------------------------------------
// Guardar en disco
// ---------------------------------------------------------------------------

fn hypr_dir() -> PathBuf {
    std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
        .unwrap_or_default()
        .join("hypr")
}

/// Fichero de monitores: `monitors.lua` si la config es Lua, si no `monitors.conf`.
pub fn target_file() -> PathBuf {
    let dir = hypr_dir();
    if dir.join("hyprland.lua").exists() {
        dir.join("monitors.lua")
    } else {
        dir.join("monitors.conf")
    }
}

/// Reglas `hl.monitor({...})` de un fichero Lua existente: (output, texto).
fn lua_blocks(src: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut rest = src;
    while let Some(start) = rest.find("hl.monitor(") {
        let after = &rest[start..];
        let Some(end) = after.find("})") else { break };
        let block = &after[..end + 2];
        if let Some(output) = block
            .split("output")
            .nth(1)
            .and_then(|s| s.split('"').nth(1))
        {
            out.push((output.to_string(), format!("{block}\n")));
        }
        rest = &after[end + 2..];
    }
    out
}

/// Regla leída de un `monitors.lua`: (output, configuración, posición).
pub type ParsedRule = (String, crate::profiles::MonitorConf, Option<(i32, i32)>);

/// Lee las reglas de monitor de un `monitors.lua` (para importarlas la primera vez).
pub fn parse_lua_rules(src: &str) -> Vec<ParsedRule> {
    fn field<'a>(block: &'a str, name: &str) -> Option<&'a str> {
        block.lines().find_map(|l| {
            let (k, v) = l.split_once('=')?;
            (k.trim() == name).then(|| v.trim().trim_end_matches(',').trim().trim_matches('"'))
        })
    }
    lua_blocks(src)
        .into_iter()
        .filter_map(|(output, block)| {
            if field(&block, "disabled") == Some("true") {
                return None;
            }
            let mode = field(&block, "mode")?;
            let (w, h, hz) = match crate::modes::parse_modeline(mode) {
                Some((w, h, hz)) => (w.to_string(), h.to_string(), format!("{hz:.2}")),
                None => {
                    let (res, hz) = mode.split_once('@')?;
                    let (w, h) = res.split_once('x')?;
                    (w.to_string(), h.to_string(), hz.to_string())
                }
            };
            let pos = field(&block, "position")
                .and_then(|p| p.split_once('x'))
                .and_then(|(x, y)| Some((x.parse().ok()?, y.parse().ok()?)));
            Some((
                output,
                crate::profiles::MonitorConf {
                    width: w.parse().ok()?,
                    height: h.parse().ok()?,
                    refresh: hz.parse().ok()?,
                    scale: field(&block, "scale")
                        .and_then(|v| v.parse().ok())
                        .unwrap_or(1.0),
                    transform: field(&block, "transform")
                        .and_then(|v| v.parse().ok())
                        .unwrap_or(0),
                    vrr: field(&block, "vrr").is_some_and(|v| v != "0" && v != "false"),
                },
                pos,
            ))
        })
        .collect()
}

/// Reglas `monitor=` de un fichero conf existente: (output, línea).
fn conf_lines(src: &str) -> Vec<(String, String)> {
    src.lines()
        .filter_map(|l| {
            let t = l.trim();
            let v = t.strip_prefix("monitor")?.trim_start().strip_prefix('=')?;
            let output = v.split(',').next()?.trim().to_string();
            Some((output, format!("{t}\n")))
        })
        .collect()
}

/// Genera el contenido a guardar: reglas de los monitores conectados + reglas previas de
/// monitores que ahora no están conectados (para no perderlas).
pub fn render_file(monitors: &[Monitor], existing: &str, lua: bool) -> String {
    let current: Vec<String> = monitors.iter().map(Monitor::output_id).collect();
    let mut s = String::from(if lua { HEADER_LUA } else { HEADER_CONF });
    for m in monitors {
        // Si el modo tapa tiene la interna desactivada, se guarda su configuración
        // real para que no arranque apagada la próxima vez.
        let m = &clamshell::effective(m);
        s.push_str(&if lua { lua_rule(m) } else { conf_rule(m) });
    }
    let previous = if lua {
        lua_blocks(existing)
    } else {
        conf_lines(existing)
    };
    let kept: Vec<_> = previous
        .into_iter()
        // Se descarta si es de un monitor conectado, tanto por `desc:` como por nombre.
        .filter(|(o, _)| !current.contains(o) && !monitors.iter().any(|m| &m.name == o))
        .collect();
    if !kept.is_empty() {
        s.push_str(if lua {
            "\n-- Monitores no conectados ahora mismo (se conservan)\n"
        } else {
            "\n# Monitores no conectados ahora mismo (se conservan)\n"
        });
        kept.iter().for_each(|(_, rule)| s.push_str(rule));
    }
    s
}

/// Guarda la disposición (con copia `.bak` del fichero anterior). Devuelve la ruta.
pub fn save(monitors: &[Monitor]) -> Result<PathBuf, String> {
    let path = target_file();
    let lua = path.extension().is_some_and(|e| e == "lua");
    let existing = std::fs::read_to_string(&path).unwrap_or_default();
    if !existing.is_empty() {
        std::fs::write(
            path.with_extension(if lua { "lua.bak" } else { "conf.bak" }),
            &existing,
        )
        .map_err(|e| format!("No se pudo crear la copia de seguridad: {e}"))?;
    }
    let content = render_file(monitors, &existing, lua);
    std::fs::write(&path, content)
        .map_err(|e| format!("No se pudo escribir {}: {e}", path.display()))?;
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mon(name: &str, desc: &str, x: i32) -> Monitor {
        serde_json::from_value(serde_json::json!({
            "id": 0, "name": name, "description": desc, "width": 1920, "height": 1080,
            "refreshRate": 60.0, "x": x, "y": 0, "scale": 1.0
        }))
        .unwrap()
    }

    const NWG: &str = r#"-- Generated by nwg-displays

hl.monitor({
    output = "desc:Lenovo Group Limited 0x9051",
    mode = "1920x1080@60.0",
    position = "2560x0",
    scale = 1.0,
    vrr = 0
})
hl.monitor({
    output = "desc:CDY XGM27PRO2KV3 0000000000001",
    mode = "2560x1440@59.95",
    position = "0x0",
    scale = 1.0,
    vrr = 0
})
"#;

    #[test]
    fn conserva_monitores_desconectados() {
        let out = render_file(
            &[mon("eDP-1", "Lenovo Group Limited 0x9051", 100)],
            NWG,
            true,
        );
        assert!(out.contains("position = \"100x0\""), "{out}");
        assert!(
            !out.contains("2560x0"),
            "la regla antigua del portátil debe reemplazarse: {out}"
        );
        assert!(out.contains("desc:CDY XGM27PRO2KV3"), "{out}");
        assert_eq!(out.matches("hl.monitor(").count(), 2, "{out}");
    }

    #[test]
    fn el_resultado_se_puede_volver_a_leer() {
        let out = render_file(&[mon("eDP-1", "Lenovo Group Limited 0x9051", 0)], NWG, true);
        let again = render_file(
            &[mon("eDP-1", "Lenovo Group Limited 0x9051", 0)],
            &out,
            true,
        );
        assert_eq!(again.matches("hl.monitor(").count(), 2, "{again}");
    }

    #[test]
    fn regla_de_espejo() {
        let mut m = mon("HDMI-A-1", "AOC", 0);
        m.mirror = Some("eDP-1".into());
        assert!(lua_rule(&m).contains("mirror = \"eDP-1\""));
        assert!(conf_rule(&m).trim_end().ends_with(",mirror,eDP-1"));
    }

    #[test]
    fn importa_reglas_de_nwg_displays() {
        let rules = parse_lua_rules(NWG);
        assert_eq!(rules.len(), 2);
        assert_eq!(rules[1].0, "desc:CDY XGM27PRO2KV3 0000000000001");
        assert_eq!(
            (rules[1].1.width, rules[1].1.height, rules[1].1.refresh),
            (2560, 1440, 59.95)
        );
    }

    #[test]
    fn conf_conserva_desconectados() {
        let src = "monitor=desc:A,1920x1080@60,0x0,1\nmonitor=desc:B,1920x1080@60,1920x0,1\n";
        let out = render_file(&[mon("DP-1", "A", 0)], src, false);
        assert!(out.contains("monitor=desc:B"), "{out}");
        assert_eq!(out.matches("monitor=desc:A").count(), 1, "{out}");
    }
}
