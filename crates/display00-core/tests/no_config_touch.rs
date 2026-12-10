//! Regresión: comprobar si la config es escribible o escanearla NO debe abrirla para
//! escritura (IN_CLOSE_WRITE hace que Hyprland recargue su config). Solo Linux.
#![cfg(target_os = "linux")]

mod common;

use display00_core::config::{can_write, include_status_in};
use display00_core::takeover::{scan_in, validate_disable};
use std::ffi::CString;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

static COUNTER: AtomicUsize = AtomicUsize::new(0);

struct Tmp(PathBuf);
impl Tmp {
    fn new() -> Self {
        common::isolate_env();
        let n = COUNTER.fetch_add(1, Ordering::SeqCst);
        let p =
            std::env::temp_dir().join(format!("display00-notouch-{}-{}", std::process::id(), n));
        let _ = fs::remove_dir_all(&p);
        fs::create_dir_all(&p).unwrap();
        Tmp(p)
    }
}
impl Drop for Tmp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

const MASK: u32 = libc::IN_CLOSE_WRITE
    | libc::IN_MODIFY
    | libc::IN_ATTRIB
    | libc::IN_CREATE
    | libc::IN_DELETE
    | libc::IN_MOVED_TO;

struct Watch(i32);
impl Watch {
    fn new(paths: &[&Path]) -> Self {
        let fd = unsafe { libc::inotify_init1(libc::IN_NONBLOCK) };
        assert!(fd >= 0, "inotify_init1 falló");
        for p in paths {
            let c = CString::new(p.to_str().unwrap()).unwrap();
            let wd = unsafe { libc::inotify_add_watch(fd, c.as_ptr(), MASK) };
            assert!(wd >= 0, "inotify_add_watch falló en {}", p.display());
        }
        Watch(fd)
    }
    /// Nombres/máscaras de los eventos pendientes (lectura no bloqueante).
    fn events(&self) -> Vec<u32> {
        let mut buf = [0u8; 4096];
        let n = unsafe { libc::read(self.0, buf.as_mut_ptr().cast(), buf.len()) };
        if n <= 0 {
            return vec![];
        }
        let mut out = vec![];
        let mut off = 0usize;
        while off + 16 <= n as usize {
            let mask = u32::from_ne_bytes(buf[off + 4..off + 8].try_into().unwrap());
            let len = u32::from_ne_bytes(buf[off + 12..off + 16].try_into().unwrap()) as usize;
            out.push(mask);
            off += 16 + len;
        }
        out
    }
}
impl Drop for Watch {
    fn drop(&mut self) {
        unsafe { libc::close(self.0) };
    }
}

const CONFLICT: &str =
    "hl.monitor({ output = \"DP-1\", mode = \"1920x1080@60\", position = \"0x0\", scale = 1 })\n";

fn run_case(with_include: bool) {
    let t = Tmp::new();
    let dir = &t.0;
    fs::create_dir_all(dir.join("config")).unwrap();
    let main_src = if with_include {
        format!("require(\"monitors\")\nrequire(\"config.extra\")\n{CONFLICT}")
    } else {
        format!("require(\"config.extra\")\n{CONFLICT}")
    };
    fs::write(dir.join("hyprland.lua"), main_src).unwrap();
    fs::write(dir.join("monitors.lua"), "-- display00\n").unwrap();
    fs::write(dir.join("config/extra.lua"), CONFLICT).unwrap();

    let main = dir.join("hyprland.lua");
    let mon = dir.join("monitors.lua");
    let extra = dir.join("config/extra.lua");
    let sub = dir.join("config");
    let w = Watch::new(&[dir, &sub, &main, &mon, &extra]);

    let st = include_status_in(dir);
    assert_eq!(st.included, with_include);
    assert!(st.writable || unsafe { libc::geteuid() } != 0);
    let conflicts = scan_in(dir).unwrap();
    assert!(!conflicts.is_empty(), "el caso debe generar conflictos");
    let _ = validate_disable(&conflicts);

    assert_eq!(w.events(), Vec::<u32>::new(), "se tocó la config (inotify)");
    // Los ficheros no se han alterado.
    assert_eq!(fs::read_to_string(&extra).unwrap(), CONFLICT);
}

#[test]
fn status_scan_validate_emit_no_inotify_events_with_include() {
    run_case(true);
}

#[test]
fn status_scan_validate_emit_no_inotify_events_without_include() {
    run_case(false);
}

#[test]
fn can_write_cases_and_no_events() {
    let t = Tmp::new();
    let f = t.0.join("hyprland.lua");
    fs::write(&f, "-- x\n").unwrap();
    let ro = t.0.join("ro.lua");
    fs::write(&ro, "-- x\n").unwrap();
    fs::set_permissions(&ro, fs::Permissions::from_mode(0o444)).unwrap();
    let missing = t.0.join("nope.lua");

    let w = Watch::new(&[&t.0, &f, &ro]);
    assert!(can_write(&f));
    assert!(!can_write(&missing));
    if unsafe { libc::geteuid() } != 0 {
        assert!(!can_write(&ro));
    }
    assert_eq!(
        w.events(),
        Vec::<u32>::new(),
        "can_write generó eventos inotify"
    );
    assert_eq!(fs::read_to_string(&f).unwrap(), "-- x\n");
}

/// Control positivo: el vigilante detecta la apertura para escritura que causaba el bug,
/// así que los tests anteriores no pasan en vacío.
#[test]
fn watcher_detects_append_open_control() {
    let t = Tmp::new();
    let f = t.0.join("hyprland.lua");
    fs::write(&f, "-- x\n").unwrap();
    let w = Watch::new(&[&f]);
    drop(fs::OpenOptions::new().append(true).open(&f).unwrap());
    assert!(
        w.events().iter().any(|m| m & libc::IN_CLOSE_WRITE != 0),
        "el vigilante no detectó IN_CLOSE_WRITE"
    );
}
