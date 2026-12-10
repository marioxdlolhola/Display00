//! Generación, aplicación y guardado de la configuración de monitores.

use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::clamshell;
use crate::ipc::{Flavor, Hyprland, MonitorCmd, config_dir, detect_flavor};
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

/// Argumento de `hyprctl keyword monitor` (la regla clásica sin `monitor=`).
pub fn classic_keyword(m: &Monitor) -> String {
    if m.disabled {
        return format!("{},disable", m.output_id());
    }
    let mirror = m
        .mirror
        .as_ref()
        .map(|src| format!(",mirror,{src}"))
        .unwrap_or_default();
    format!(
        "{},{},{}x{},{},transform,{},vrr,{}{mirror}",
        m.output_id(),
        mode_or_preferred(m),
        m.x,
        m.y,
        trim_float(m.scale),
        m.transform,
        u8::from(m.vrr)
    )
}

/// Regla en formato clásico `hyprland.conf`.
pub fn conf_rule(m: &Monitor) -> String {
    format!("monitor={}\n", classic_keyword(m))
}

fn cmd(m: &Monitor) -> MonitorCmd {
    MonitorCmd {
        lua: lua_rule(m),
        classic: classic_keyword(m),
    }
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
    let mut cmds: Vec<MonitorCmd> = Vec::new();
    cmds.extend(
        monitors
            .iter()
            .filter(|m| !m.disabled && m.mirror.is_none())
            .map(cmd),
    );
    cmds.extend(
        monitors
            .iter()
            .filter(|m| !m.disabled && m.mirror.is_some())
            .map(cmd),
    );
    cmds.extend(
        monitors
            .iter()
            .filter(|m| m.disabled && !clamshell::is_held(m))
            .map(cmd),
    );
    hypr.apply_monitor_cmds(&cmds)
}

// ---------------------------------------------------------------------------
// Guardar en disco
// ---------------------------------------------------------------------------

/// Fichero de monitores: `monitors.lua` si la config es Lua, si no `monitors.conf`.
pub fn target_file() -> PathBuf {
    monitors_file(&config_dir())
}

pub(crate) fn monitors_file(dir: &Path) -> PathBuf {
    match detect_flavor(dir) {
        Flavor::Lua => dir.join("monitors.lua"),
        Flavor::Classic => dir.join("monitors.conf"),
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

// ---------------------------------------------------------------------------
// Comprobar / añadir el include del fichero de monitores en la config principal
// ---------------------------------------------------------------------------

/// Si la configuración principal carga el fichero de monitores de Display00.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct IncludeStatus {
    pub flavor: Flavor,
    /// Fichero de monitores que escribe Display00.
    pub file: PathBuf,
    /// Configuración principal (`hyprland.lua` / `hyprland.conf`).
    pub main: PathBuf,
    pub included: bool,
    /// `false` si la config principal es de solo lectura (p. ej. NixOS / Home Manager).
    pub writable: bool,
    /// Línea que hay que añadir a la config principal.
    pub line: String,
}

pub fn include_status() -> IncludeStatus {
    include_status_in(&config_dir())
}

fn tilde(p: &Path) -> String {
    match std::env::var_os("HOME").map(PathBuf::from) {
        Some(h) if p.starts_with(&h) => format!("~/{}", p.strip_prefix(h).unwrap().display()),
        _ => p.display().to_string(),
    }
}

/// Líneas de código (sin comentarios ni vacías).
fn code_lines(src: &str, comment: &str) -> Vec<String> {
    src.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with(comment))
        .map(str::to_owned)
        .collect()
}

/// ¿Esta línea carga el fichero de monitores `monitors.(lua|conf)` de la carpeta?
fn line_includes(flavor: Flavor, line: &str, file: &Path) -> bool {
    let name = file.file_name().and_then(|n| n.to_str()).unwrap_or("");
    match flavor {
        Flavor::Lua => {
            // `require("monitors")` (relativo a la carpeta) o la ruta completa; no
            // `config.monitors`, que es otro fichero.
            (line.contains("require") || line.contains("dofile") || line.contains("loadfile"))
                && (line.contains(name)
                    || line.contains("\"monitors\"")
                    || line.contains("'monitors'"))
                && !line.contains("config.monitors")
                && !line.contains("config/monitors")
        }
        Flavor::Classic => {
            let Some(path) = source_path(line) else {
                return false;
            };
            path.ends_with(name) || (path.ends_with("/*.conf") && path.contains("hypr"))
        }
    }
}

fn source_path(line: &str) -> Option<&str> {
    let v = line
        .strip_prefix("source")?
        .trim_start()
        .strip_prefix('=')?;
    Some(v.trim())
}

/// Ficheros que carga una línea (un nivel de profundidad).
fn sourced_file(flavor: Flavor, line: &str, dir: &Path) -> Option<PathBuf> {
    match flavor {
        Flavor::Classic => {
            let p = source_path(line)?;
            let p = match p.strip_prefix("~/") {
                Some(rest) => PathBuf::from(std::env::var_os("HOME")?).join(rest),
                None => dir.join(p),
            };
            Some(p)
        }
        Flavor::Lua => {
            let rest = line.split("require").nth(1)?;
            let name = rest.split(['"', '\'']).nth(1)?;
            let rel = name.replace('.', "/");
            [format!("{rel}.lua"), format!("{rel}/init.lua")]
                .into_iter()
                .map(|f| dir.join(f))
                .find(|p| p.exists())
        }
    }
}

fn is_included(flavor: Flavor, dir: &Path, main_src: &str, file: &Path) -> bool {
    let comment = if flavor == Flavor::Lua { "--" } else { "#" };
    let lines = code_lines(main_src, comment);
    if lines.iter().any(|l| line_includes(flavor, l, file)) {
        return true;
    }
    lines
        .iter()
        .filter_map(|l| sourced_file(flavor, l, dir))
        .filter_map(|p| std::fs::read_to_string(p).ok())
        .any(|src| {
            code_lines(&src, comment)
                .iter()
                .any(|l| line_includes(flavor, l, file))
        })
}

/// ¿Se puede escribir en el fichero? No si es de solo lectura o vive en /nix/store.
fn is_writable(path: &Path) -> bool {
    let Ok(real) = std::fs::canonicalize(path) else {
        return false;
    };
    if real.starts_with("/nix/store") {
        return false;
    }
    std::fs::metadata(&real).is_ok_and(|m| !m.permissions().readonly())
        && std::fs::OpenOptions::new().append(true).open(&real).is_ok()
}

pub fn include_status_in(dir: &Path) -> IncludeStatus {
    let flavor = detect_flavor(dir);
    let file = monitors_file(dir);
    let (main, line) = match flavor {
        Flavor::Lua => (
            dir.join("hyprland.lua"),
            "require(\"monitors\")".to_string(),
        ),
        Flavor::Classic => (
            dir.join("hyprland.conf"),
            format!("source = {}", tilde(&file)),
        ),
    };
    let included =
        std::fs::read_to_string(&main).is_ok_and(|src| is_included(flavor, dir, &src, &file));
    IncludeStatus {
        flavor,
        writable: is_writable(&main),
        file,
        main,
        included,
        line,
    }
}

/// Añade el include a la config principal (con copia `.bak`). Crea el fichero de
/// monitores vacío si no existe, para que cargarlo no falle.
pub fn add_include() -> Result<(), String> {
    add_include_in(&config_dir())
}

pub fn add_include_in(dir: &Path) -> Result<(), String> {
    let st = include_status_in(dir);
    if st.included {
        return Ok(());
    }
    if !st.main.exists() {
        return Err(format!("No se encuentra {}", st.main.display()));
    }
    if crate::takeover::reenable_include_in(dir)? {
        return Ok(());
    }
    if !st.writable {
        return Err(format!(
            "{} es de solo lectura (NixOS / Home Manager u otro gestor de configuración). \
             Añade esta línea a tu configuración de Hyprland y reconstruye: {}",
            st.main.display(),
            st.line
        ));
    }
    let existing = std::fs::read_to_string(&st.main)
        .map_err(|e| format!("No se pudo leer {}: {e}", st.main.display()))?;
    let mut bak = st.main.clone().into_os_string();
    bak.push(".bak");
    std::fs::write(&bak, &existing)
        .map_err(|e| format!("No se pudo crear la copia de seguridad: {e}"))?;
    if !st.file.exists() {
        let header = if st.flavor == Flavor::Lua {
            HEADER_LUA
        } else {
            HEADER_CONF
        };
        std::fs::write(&st.file, header)
            .map_err(|e| format!("No se pudo crear {}: {e}", st.file.display()))?;
    }
    let comment = if st.flavor == Flavor::Lua { "--" } else { "#" };
    let sep = if existing.ends_with('\n') || existing.is_empty() {
        ""
    } else {
        "\n"
    };
    // Solo se añade al final (abriendo la ruta real): un enlace simbólico de dotfiles se
    // conserva y el contenido existente no se reescribe.
    use std::io::Write;
    let text = format!(
        "{sep}\n{comment} Display00: monitores guardados desde la app\n{}\n",
        st.line
    );
    std::fs::OpenOptions::new()
        .append(true)
        .open(&st.main)
        .and_then(|mut f| f.write_all(text.as_bytes()))
        .map_err(|e| format!("No se pudo escribir {}: {e}", st.main.display()))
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

    fn tmpdir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("d00-cfg-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn keyword_clasico() {
        let mut m = mon("DP-1", "AOC", 0);
        m.mirror = Some("eDP-1".into());
        let k = classic_keyword(&m);
        assert!(k.starts_with("desc:AOC,"), "{k}");
        assert!(!k.ends_with('\n') && !k.starts_with("monitor="), "{k}");
        assert_eq!(conf_rule(&m), format!("monitor={k}\n"));
        m.disabled = true;
        assert_eq!(classic_keyword(&m), "desc:AOC,disable");
    }

    #[test]
    fn include_lua() {
        let d = tmpdir("lua");
        let main = d.join("hyprland.lua");
        std::fs::write(
            &main,
            "-- require(\"monitors\")\nrequire(\"config.monitors\")\n",
        )
        .unwrap();
        let st = include_status_in(&d);
        assert_eq!(st.flavor, Flavor::Lua);
        assert!(!st.included && st.writable, "{st:?}");
        add_include_in(&d).unwrap();
        assert!(include_status_in(&d).included);
        assert!(d.join("monitors.lua").exists());
        assert!(d.join("hyprland.lua.bak").exists());
        let n = std::fs::read_to_string(&main).unwrap().len();
        add_include_in(&d).unwrap(); // idempotente
        assert_eq!(std::fs::read_to_string(&main).unwrap().len(), n);
    }

    #[test]
    fn include_lua_en_un_nivel() {
        let d = tmpdir("lua1");
        std::fs::create_dir_all(d.join("config")).unwrap();
        std::fs::write(d.join("hyprland.lua"), "require(\"config.all\")\n").unwrap();
        std::fs::write(d.join("config/all.lua"), "require(\"monitors\")\n").unwrap();
        assert!(include_status_in(&d).included);
    }

    #[test]
    fn include_clasico() {
        let d = tmpdir("conf");
        let main = d.join("hyprland.conf");
        std::fs::write(
            &main,
            "# source = ~/.config/hypr/monitors.conf\nmonitor=,preferred,auto,1",
        )
        .unwrap();
        let st = include_status_in(&d);
        assert_eq!(st.flavor, Flavor::Classic);
        assert!(!st.included);
        assert!(st.line.starts_with("source = ") && st.line.ends_with("monitors.conf"));
        add_include_in(&d).unwrap();
        assert!(include_status_in(&d).included);
        let txt = std::fs::read_to_string(&main).unwrap();
        assert!(txt.contains("preferred,auto,1\n"), "{txt}");
    }

    #[test]
    fn include_respeta_enlace_simbolico() {
        let d = tmpdir("link");
        let real = d.join("dotfiles-hyprland.conf");
        std::fs::write(&real, "monitor=,preferred,auto,1\n").unwrap();
        std::os::unix::fs::symlink(&real, d.join("hyprland.conf")).unwrap();
        add_include_in(&d).unwrap();
        assert!(d.join("hyprland.conf").is_symlink());
        assert!(
            std::fs::read_to_string(&real)
                .unwrap()
                .contains("source = ")
        );
    }

    #[test]
    fn include_solo_lectura() {
        use std::os::unix::fs::PermissionsExt;
        let d = tmpdir("ro");
        let main = d.join("hyprland.conf");
        std::fs::write(&main, "").unwrap();
        std::fs::set_permissions(&main, std::fs::Permissions::from_mode(0o444)).unwrap();
        let st = include_status_in(&d);
        assert!(!st.writable);
        let err = add_include_in(&d).unwrap_err();
        assert!(
            err.contains("solo lectura") && err.contains(&st.line),
            "{err}"
        );
    }
}
