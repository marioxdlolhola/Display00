//! Tests de integración de `display00_core::takeover`. Solo usan directorios temporales.

use display00_core::takeover::*;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

static COUNTER: AtomicUsize = AtomicUsize::new(0);
static HOME_LOCK: Mutex<()> = Mutex::new(());

struct Tmp(PathBuf);
impl Tmp {
    fn new() -> Self {
        backup_root();
        let n = COUNTER.fetch_add(1, Ordering::SeqCst);
        let p = std::env::temp_dir().join(format!(
            "display00-takeover-it-{}-{}",
            std::process::id(),
            n
        ));
        let _ = fs::remove_dir_all(&p);
        fs::create_dir_all(&p).unwrap();
        Tmp(p)
    }
    fn p(&self) -> &Path {
        &self.0
    }
    fn write(&self, rel: &str, content: &str) -> PathBuf {
        let f = self.0.join(rel);
        fs::create_dir_all(f.parent().unwrap()).unwrap();
        fs::write(&f, content).unwrap();
        f
    }
    fn read(&self, rel: &str) -> String {
        fs::read_to_string(self.0.join(rel)).unwrap()
    }
}
impl Drop for Tmp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn kinds(c: &[Conflict]) -> Vec<ConflictKind> {
    c.iter().map(|c| c.kind.clone()).collect()
}

fn backups_of(dir: &Path, name: &str) -> Vec<PathBuf> {
    // Las copias van a DISPLAY00_BACKUP_DIR, con la ruta real del original en el nombre.
    let want = format!(
        "{}.display00-bak-",
        fs::canonicalize(dir)
            .unwrap()
            .join(name)
            .to_string_lossy()
            .replace('/', "%")
    );
    fs::read_dir(backup_root())
        .map(|r| r.flatten().map(|e| e.path()).collect::<Vec<_>>())
        .unwrap_or_default()
        .into_iter()
        .filter(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.starts_with(&want))
        })
        .collect()
}

fn backup_root() -> PathBuf {
    static ONCE: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
    ONCE.get_or_init(|| {
        let p =
            std::env::temp_dir().join(format!("display00-takeover-it-bak-{}", std::process::id()));
        let _ = fs::create_dir_all(&p);
        // SAFETY: se fija antes de cualquier uso concurrente (OnceLock) y nadie más lo cambia.
        unsafe { std::env::set_var("DISPLAY00_BACKUP_DIR", &p) };
        p
    })
    .clone()
}

fn with_home<R>(home: &Path, f: impl FnOnce() -> R) -> R {
    let _g = HOME_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let old = std::env::var_os("HOME");
    // SAFETY: serializado por HOME_LOCK; ningún otro test de este binario lee HOME sin el lock.
    unsafe { std::env::set_var("HOME", home) };
    let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(f));
    unsafe {
        match old {
            Some(v) => std::env::set_var("HOME", v),
            None => std::env::remove_var("HOME"),
        }
    }
    match r {
        Ok(r) => r,
        Err(e) => std::panic::resume_unwind(e),
    }
}

#[test]
fn markers_constants() {
    assert_eq!(MARKER_CONF, "# [Display00] desactivado: ");
    assert_eq!(MARKER_LUA, "-- [Display00] desactivado: ");
}

#[test]
fn empty_dir_and_clean_config_have_no_conflicts() {
    let t = Tmp::new();
    assert!(scan_in(t.p()).map(|v| v.is_empty()).unwrap_or(true));
    t.write(
        "hyprland.conf",
        "general {\n    gaps_in = 5\n}\nbind = SUPER, Q, exec, kitty\n",
    );
    assert!(scan_in(t.p()).unwrap().is_empty());
}

#[test]
fn classic_monitor_rules_with_spacing_variants() {
    let t = Tmp::new();
    t.write(
        "hyprland.conf",
        "monitor=DP-1,1920x1080@60,0x0,1\nmonitor = DP-2, preferred, auto, 1\n  monitor   =   HDMI-A-1,disable\n\tmonitor= ,preferred,auto,1\nbind = SUPER, Q, exec, kitty\n",
    );
    let c = scan_in(t.p()).unwrap();
    assert_eq!(c.len(), 4, "{c:?}");
    assert!(c.iter().all(|c| c.kind == ConflictKind::MonitorRule));
    let lines: Vec<_> = c.iter().map(|c| (c.start_line, c.end_line)).collect();
    assert_eq!(lines, vec![(1, 1), (2, 2), (3, 3), (4, 4)]);
    assert!(c[0].text.contains("DP-1"));
    assert!(c.iter().all(|c| c.file == t.p().join("hyprland.conf")));
}

#[test]
fn commented_lines_are_ignored() {
    let t = Tmp::new();
    t.write(
        "hyprland.conf",
        "# monitor=DP-1,preferred,auto,1\n  # monitor = DP-2,preferred,auto,1\n# source = ~/.config/hypr/nwg-monitors.conf\n# [Display00] desactivado: monitor=DP-3,preferred,auto,1\n",
    );
    t.write(
        "hyprland.lua",
        "-- hl.monitor({ output = \"DP-1\" })\n-- require(\"config.monitors\")\n",
    );
    assert!(scan_in(t.p()).unwrap().is_empty());
    fs::remove_file(t.p().join("hyprland.lua")).unwrap();
    assert!(scan_in(t.p()).unwrap().is_empty());
}

#[test]
fn monitorv2_block_multiline() {
    let t = Tmp::new();
    let src = "general {\n  gaps_in = 1\n}\nmonitorv2 {\n    output = DP-1\n    mode = 1920x1080@60\n    position = 0x0\n}\nbind = a, b, exec, c\n";
    t.write("hyprland.conf", src);
    let c = scan_in(t.p()).unwrap();
    assert_eq!(c.len(), 1, "{c:?}");
    assert_eq!(c[0].kind, ConflictKind::MonitorV2Block);
    assert_eq!((c[0].start_line, c[0].end_line), (4, 8));
    assert!(c[0].text.contains("output = DP-1") && c[0].text.contains('}'));
}

#[test]
fn nwg_displays_source_is_source_monitors_not_descended() {
    let t = Tmp::new();
    t.write(
        "hyprland.conf",
        "source = nwg-monitors.conf\nbind = a, b, exec, c\n",
    );
    // Su contenido no debe reportarse (no se desciende).
    t.write("nwg-monitors.conf", "monitor=DP-1,1920x1080@60,0x0,1\n");
    let c = scan_in(t.p()).unwrap();
    assert_eq!(kinds(&c), vec![ConflictKind::SourceMonitors], "{c:?}");
    assert_eq!(c[0].file, t.p().join("hyprland.conf"));
    assert_eq!(c[0].start_line, 1);
}

#[test]
fn tilde_source_of_nwg_monitors() {
    let t = Tmp::new();
    let home = t.p().join("home");
    let dir = home.join(".config/hypr");
    fs::create_dir_all(&dir).unwrap();
    fs::write(
        dir.join("hyprland.conf"),
        "source = ~/.config/hypr/nwg-monitors.conf\nsource = ~/.config/hypr/monitors.conf\n",
    )
    .unwrap();
    fs::write(
        dir.join("nwg-monitors.conf"),
        "monitor=DP-1,preferred,auto,1\n",
    )
    .unwrap();
    fs::write(dir.join("monitors.conf"), "monitor=DP-9,preferred,auto,1\n").unwrap();
    let c = with_home(&home, || scan_in(&dir).unwrap());
    assert_eq!(kinds(&c), vec![ConflictKind::SourceMonitors], "{c:?}");
    assert_eq!(c[0].start_line, 1);
}

#[test]
fn own_monitors_file_and_include_are_skipped_classic() {
    let t = Tmp::new();
    t.write(
        "hyprland.conf",
        "source = monitors.conf\nbind = a, b, exec, c\n",
    );
    t.write("monitors.conf", "monitor=DP-1,preferred,auto,1\n");
    assert!(scan_in(t.p()).unwrap().is_empty());
}

#[test]
fn own_include_with_tilde_is_skipped() {
    let t = Tmp::new();
    let home = t.p().join("home");
    let dir = home.join(".config/hypr");
    fs::create_dir_all(&dir).unwrap();
    fs::write(
        dir.join("hyprland.conf"),
        "source = ~/.config/hypr/monitors.conf\n",
    )
    .unwrap();
    fs::write(dir.join("monitors.conf"), "monitor=DP-1,preferred,auto,1\n").unwrap();
    let c = with_home(&home, || scan_in(&dir).unwrap());
    assert!(c.is_empty(), "{c:?}");
}

#[test]
fn glob_matching_a_monitors_file_is_not_disabled_whole() {
    let t = Tmp::new();
    t.write("hyprland.conf", "source = conf.d/*.conf\n");
    t.write("conf.d/binds.conf", "bind = SUPER, Q, exec, kitty\n");
    t.write("conf.d/monitors-old.conf", "monitor=DP-1,1920x1080,0x0,1\n");
    let c = scan_in(t.p()).unwrap();
    // Solo la regla del fichero de monitores; la línea `source` (y los binds) se conservan.
    assert_eq!(kinds(&c), vec![ConflictKind::MonitorRule], "{c:?}");
    assert!(c[0].file.ends_with("conf.d/monitors-old.conf"), "{c:?}");
    disable_in(t.p(), &c).unwrap();
    assert_eq!(t.read("hyprland.conf"), "source = conf.d/*.conf\n");
    assert_eq!(
        t.read("conf.d/binds.conf"),
        "bind = SUPER, Q, exec, kitty\n"
    );
    assert!(
        t.read("conf.d/monitors-old.conf")
            .starts_with("# [Display00] desactivado: ")
    );
}

#[test]
fn nested_sources_relative_and_glob() {
    let t = Tmp::new();
    t.write(
        "hyprland.conf",
        "source = conf/a.conf\nsource = extra/*.conf\n",
    );
    t.write("conf/a.conf", "# nada\nsource = b.conf\n");
    t.write(
        "conf/b.conf",
        "general {\n}\nmonitor=DP-1,1920x1080,0x0,1\n",
    );
    t.write("extra/one.conf", "monitor = DP-2,preferred,auto,1\n");
    let mut c = scan_in(t.p()).unwrap();
    c.sort_by(|a, b| a.file.cmp(&b.file));
    assert_eq!(c.len(), 2, "{c:?}");
    assert!(
        c.iter()
            .any(|c| c.file.ends_with("conf/b.conf") && c.start_line == 3)
    );
    assert!(
        c.iter()
            .any(|c| c.file.ends_with("extra/one.conf") && c.start_line == 1)
    );
}

#[test]
fn source_cycle_terminates() {
    let t = Tmp::new();
    t.write("hyprland.conf", "source = a.conf\n");
    t.write("a.conf", "source = b.conf\nmonitor=DP-1,preferred,auto,1\n");
    t.write("b.conf", "source = a.conf\nsource = hyprland.conf\n");
    let c = scan_in(t.p()).unwrap();
    assert_eq!(c.len(), 1, "{c:?}");
    assert!(c[0].file.ends_with("a.conf"));
    assert_eq!(c[0].start_line, 2);
}

#[test]
fn lua_multiline_monitor_with_nested_braces_and_strings() {
    let t = Tmp::new();
    let src = r#"local x = 1
hl.monitor({
    output = "DP-1)",
    mode = "1920x1080@60",
    position = { x = 0, y = 0 },
    description = "weird } name ) here",
    scale = 1,
})
hl.bind("SUPER+Q", function() end)
"#;
    t.write("hyprland.lua", src);
    let c = scan_in(t.p()).unwrap();
    assert_eq!(c.len(), 1, "{c:?}");
    assert_eq!(c[0].kind, ConflictKind::LuaMonitor);
    assert_eq!((c[0].start_line, c[0].end_line), (2, 8));
    assert!(c[0].text.contains("weird } name ) here"));
}

#[test]
fn lua_single_line_monitor_and_multiple_calls() {
    let t = Tmp::new();
    t.write(
        "hyprland.lua",
        "hl.monitor({ output = \"DP-1\", mode = \"preferred\" })\nhl.monitor({\n  output = \"DP-2\",\n})\n",
    );
    let c = scan_in(t.p()).unwrap();
    assert_eq!(c.len(), 2, "{c:?}");
    assert_eq!((c[0].start_line, c[0].end_line), (1, 1));
    assert_eq!((c[1].start_line, c[1].end_line), (2, 4));
    assert!(c.iter().all(|c| c.kind == ConflictKind::LuaMonitor));
}

#[test]
fn lua_require_config_monitors_is_source_monitors_not_descended() {
    let t = Tmp::new();
    t.write(
        "hyprland.lua",
        "require(\"config.keybinds\")\nrequire(\"config.monitors\")\n",
    );
    t.write("config/keybinds.lua", "-- binds\n");
    t.write("config/monitors.lua", "hl.monitor({ output = \"DP-1\" })\n");
    let c = scan_in(t.p()).unwrap();
    assert_eq!(kinds(&c), vec![ConflictKind::SourceMonitors], "{c:?}");
    assert_eq!(c[0].file, t.p().join("hyprland.lua"));
    assert_eq!(c[0].start_line, 2);
}

#[test]
fn lua_nested_require_and_own_file_skipped() {
    let t = Tmp::new();
    t.write(
        "hyprland.lua",
        "require(\"config.all\")\nrequire(\"monitors\")\n",
    );
    t.write("config/all.lua", "hl.monitor({\n  output = \"DP-1\",\n})\n");
    t.write("monitors.lua", "hl.monitor({ output = \"DP-7\" })\n");
    let c = scan_in(t.p()).unwrap();
    assert_eq!(c.len(), 1, "{c:?}");
    assert!(c[0].file.ends_with("config/all.lua"));
    assert_eq!((c[0].start_line, c[0].end_line), (1, 3));
}

#[test]
fn lua_require_cycle_terminates() {
    let t = Tmp::new();
    t.write("hyprland.lua", "require(\"a\")\n");
    t.write(
        "a.lua",
        "require(\"b\")\nhl.monitor({ output = \"DP-1\" })\n",
    );
    t.write("b.lua", "require(\"a\")\nrequire(\"hyprland\")\n");
    let c = scan_in(t.p()).unwrap();
    assert_eq!(c.len(), 1, "{c:?}");
    assert!(c[0].file.ends_with("a.lua"));
}

#[test]
fn lua_preferred_over_conf() {
    let t = Tmp::new();
    t.write("hyprland.conf", "monitor=DP-1,preferred,auto,1\n");
    t.write("hyprland.lua", "-- vacío\n");
    assert!(scan_in(t.p()).unwrap().is_empty());
}

#[test]
fn disable_classic_prefixes_lines_creates_backup_and_is_idempotent() {
    let t = Tmp::new();
    let orig = "general {\n}\n  monitor = DP-1,preferred,auto,1\nmonitorv2 {\n    output = DP-2\n}\nsource = nwg-monitors.conf\nbind = a, b, exec, c\n";
    t.write("hyprland.conf", orig);
    t.write("nwg-monitors.conf", "monitor=DP-9,preferred,auto,1\n");
    let c = scan_in(t.p()).unwrap();
    assert_eq!(c.len(), 3);
    let files = disable_in(t.p(), &c).unwrap();
    assert!(!files.is_empty());

    let after = t.read("hyprland.conf");
    let m = MARKER_CONF;
    let expected = format!(
        "general {{\n}}\n{m}  monitor = DP-1,preferred,auto,1\n{m}monitorv2 {{\n{m}    output = DP-2\n{m}}}\n{m}source = nwg-monitors.conf\nbind = a, b, exec, c\n"
    );
    assert_eq!(after, expected);

    let baks = backups_of(t.p(), "hyprland.conf");
    assert_eq!(baks.len(), 1, "{baks:?}");
    assert_eq!(fs::read_to_string(&baks[0]).unwrap(), orig);

    assert!(scan_in(t.p()).unwrap().is_empty());
}

#[test]
fn disable_lua_uses_lua_marker() {
    let t = Tmp::new();
    let orig = "hl.monitor({\n    output = \"DP-1\",\n    description = \"a ) b }\",\n})\nrequire(\"config.monitors\")\nhl.bind()\n";
    t.write("hyprland.lua", orig);
    let c = scan_in(t.p()).unwrap();
    assert_eq!(c.len(), 2);
    disable_in(t.p(), &c).unwrap();
    let after = t.read("hyprland.lua");
    let m = MARKER_LUA;
    assert_eq!(
        after,
        format!(
            "{m}hl.monitor({{\n{m}    output = \"DP-1\",\n{m}    description = \"a ) b }}\",\n{m}}})\n{m}require(\"config.monitors\")\nhl.bind()\n"
        )
    );
    assert_eq!(
        fs::read_to_string(&backups_of(t.p(), "hyprland.lua")[0]).unwrap(),
        orig
    );
    assert!(scan_in(t.p()).unwrap().is_empty());
}

#[test]
fn disable_across_multiple_files() {
    let t = Tmp::new();
    t.write(
        "hyprland.conf",
        "source = a.conf\nmonitor=DP-1,preferred,auto,1\n",
    );
    t.write(
        "a.conf",
        "monitor=DP-2,preferred,auto,1\nbind = a, b, exec, c\n",
    );
    let c = scan_in(t.p()).unwrap();
    assert_eq!(c.len(), 2);
    let files = disable_in(t.p(), &c).unwrap();
    assert_eq!(files.len(), 2, "{files:?}");
    assert!(scan_in(t.p()).unwrap().is_empty());
    assert_eq!(backups_of(t.p(), "a.conf").len(), 1);
    assert_eq!(backups_of(t.p(), "hyprland.conf").len(), 1);
}

#[test]
fn disable_empty_list_is_noop() {
    let t = Tmp::new();
    t.write("hyprland.conf", "bind = a, b, exec, c\n");
    let files = disable_in(t.p(), &[]).unwrap();
    assert!(files.is_empty());
    assert_eq!(t.read("hyprland.conf"), "bind = a, b, exec, c\n");
    assert!(backups_of(t.p(), "hyprland.conf").is_empty());
}

#[test]
fn symlinked_main_config_stays_symlink() {
    use std::os::unix::fs::symlink;
    let t = Tmp::new();
    let real = t.write("dotfiles/hyprland.conf", "monitor=DP-1,preferred,auto,1\n");
    let link = t.p().join("hyprland.conf");
    symlink(&real, &link).unwrap();
    let c = scan_in(t.p()).unwrap();
    assert_eq!(c.len(), 1);
    disable_in(t.p(), &c).unwrap();
    assert!(
        fs::symlink_metadata(&link)
            .unwrap()
            .file_type()
            .is_symlink()
    );
    assert_eq!(fs::read_link(&link).unwrap(), real);
    assert!(fs::read_to_string(&real).unwrap().starts_with(MARKER_CONF));
    assert!(scan_in(t.p()).unwrap().is_empty());
    restore_in(t.p()).unwrap();
    assert!(
        fs::symlink_metadata(&link)
            .unwrap()
            .file_type()
            .is_symlink()
    );
    assert_eq!(
        fs::read_to_string(&real).unwrap(),
        "monitor=DP-1,preferred,auto,1\n"
    );
}

#[test]
fn restore_roundtrip_classic_byte_identical() {
    let t = Tmp::new();
    let main = "source = a.conf\nsource = nwg-monitors.conf\n\tmonitor = DP-1,preferred,auto,1\nmonitorv2 {\n  output = DP-2\n}\n\n# comentario\nsource = monitors.conf\nbind = a, b, exec, c\n";
    let a = "monitor=DP-3,preferred,auto,1   \r\nmonitor= DP-4,disable";
    t.write("hyprland.conf", main);
    t.write("a.conf", a);
    t.write("nwg-monitors.conf", "monitor=DP-9,preferred,auto,1\n");
    t.write("monitors.conf", "monitor=DP-5,preferred,auto,1\n");
    let c = scan_in(t.p()).unwrap();
    assert_eq!(c.len(), 5, "{c:?}");
    disable_in(t.p(), &c).unwrap();
    assert!(scan_in(t.p()).unwrap().is_empty());
    let n = restore_in(t.p()).unwrap();
    assert!(n >= 1);

    // El fichero ajeno vuelve idéntico; el principal también salvo nuestro include.
    assert_eq!(t.read("a.conf"), a);
    let expected_main = main.replace(
        "source = monitors.conf\n",
        "# [Display00] include desactivado: source = monitors.conf\n",
    );
    assert_eq!(t.read("hyprland.conf"), expected_main);
    assert_eq!(t.read("monitors.conf"), "monitor=DP-5,preferred,auto,1\n");
    // Tras restaurar los conflictos vuelven a existir.
    assert_eq!(scan_in(t.p()).unwrap().len(), 5);
}

#[test]
fn restore_roundtrip_lua_byte_identical() {
    let t = Tmp::new();
    let main = "require(\"config.all\")\nrequire(\"config.monitors\")\nrequire(\"monitors\")\n";
    let all = "hl.monitor({\n  output = \"DP-1\", -- )\n  pos = { x = 0 },\n})\nlocal s = \"}\"\n";
    t.write("hyprland.lua", main);
    t.write("config/all.lua", all);
    t.write("config/monitors.lua", "hl.monitor({ output = \"DP-8\" })\n");
    t.write("monitors.lua", "hl.monitor({ output = \"DP-5\" })\n");
    let c = scan_in(t.p()).unwrap();
    assert_eq!(c.len(), 2, "{c:?}");
    disable_in(t.p(), &c).unwrap();
    assert!(scan_in(t.p()).unwrap().is_empty());
    restore_in(t.p()).unwrap();
    assert_eq!(t.read("config/all.lua"), all);
    assert_eq!(
        t.read("hyprland.lua"),
        "require(\"config.all\")\nrequire(\"config.monitors\")\n-- [Display00] include desactivado: require(\"monitors\")\n"
    );
}

#[test]
fn restore_with_nothing_disabled_returns_zero_and_changes_nothing() {
    let t = Tmp::new();
    let src = "bind = a, b, exec, c\n";
    t.write("hyprland.conf", src);
    assert_eq!(restore_in(t.p()).unwrap(), 0);
    assert_eq!(t.read("hyprland.conf"), src);
}

#[test]
fn readonly_file_is_err_and_no_partial_modification() {
    use std::os::unix::fs::PermissionsExt;
    let t = Tmp::new();
    let main = "source = ro.conf\nmonitor=DP-1,preferred,auto,1\n";
    let ro = "monitor=DP-2,preferred,auto,1\n";
    t.write("hyprland.conf", main);
    let ro_path = t.write("ro.conf", ro);
    let c = scan_in(t.p()).unwrap();
    assert_eq!(c.len(), 2);
    fs::set_permissions(&ro_path, fs::Permissions::from_mode(0o444)).unwrap();
    // Si somos root el modo no impide escribir: no se puede probar.
    if fs::OpenOptions::new().append(true).open(&ro_path).is_ok() {
        eprintln!("skip: se puede escribir en ficheros 0444 (root?)");
        return;
    }
    let r = disable_in(t.p(), &c);
    assert!(r.is_err(), "{r:?}");
    assert_eq!(t.read("hyprland.conf"), main, "modificación parcial");
    assert_eq!(t.read("ro.conf"), ro);
    assert!(backups_of(t.p(), "hyprland.conf").is_empty());
    fs::set_permissions(&ro_path, fs::Permissions::from_mode(0o644)).unwrap();
}

#[test]
fn backups_are_distinct_per_file_and_hold_original() {
    let t = Tmp::new();
    let main = "monitor=DP-1,preferred,auto,1\n";
    t.write("hyprland.conf", main);
    let c = scan_in(t.p()).unwrap();
    let files = disable_in(t.p(), &c).unwrap();
    let baks = backups_of(t.p(), "hyprland.conf");
    assert_eq!(baks.len(), 1);
    assert_eq!(files, baks, "disable_in devuelve las rutas de backup");
    assert_eq!(fs::read_to_string(&baks[0]).unwrap(), main);
    // Los backups no son tratados como configuración al escanear.
    assert!(scan_in(t.p()).unwrap().is_empty());
}
