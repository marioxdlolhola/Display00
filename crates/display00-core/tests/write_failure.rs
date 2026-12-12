//! Escritura que falla a medias (disco lleno, cuota, límite de tamaño): el fichero de
//! configuración nunca puede quedar truncado. Va en su propio binario de test porque
//! `RLIMIT_FSIZE` afecta a todo el proceso.

use display00_core::takeover;

/// Ejecuta `f` con los ficheros limitados a `bytes` (las escrituras más allá fallan con
/// EFBIG en lugar de matar el proceso con SIGXFSZ).
fn with_file_limit<T>(bytes: u64, f: impl FnOnce() -> T) -> T {
    // SAFETY: llamadas sin precondiciones; este binario solo tiene este test.
    unsafe {
        libc::signal(libc::SIGXFSZ, libc::SIG_IGN);
        let lim = libc::rlimit {
            rlim_cur: bytes,
            rlim_max: libc::RLIM_INFINITY,
        };
        libc::setrlimit(libc::RLIMIT_FSIZE, &lim);
    }
    let r = f();
    unsafe {
        let lim = libc::rlimit {
            rlim_cur: libc::RLIM_INFINITY,
            rlim_max: libc::RLIM_INFINITY,
        };
        libc::setrlimit(libc::RLIMIT_FSIZE, &lim);
    }
    r
}

#[test]
fn una_escritura_fallida_no_trunca_la_configuracion() {
    let base = std::env::temp_dir().join(format!("d00-wfail-{}", std::process::id()));
    let dir = base.join("hypr");
    std::fs::create_dir_all(&dir).unwrap();
    // SAFETY: único test del binario; las copias de seguridad van a la carpeta temporal.
    unsafe { std::env::set_var("DISPLAY00_BACKUP_DIR", base.join("backups")) };
    let mut src = String::from("# [Display00] desactivado: monitor=DP-1,preferred,auto,1\n");
    for i in 0..400 {
        src.push_str(&format!(
            "bind = SUPER, {i}, exec, algo-bastante-largo-{i}\n"
        ));
    }
    let conf = dir.join("hyprland.conf");
    std::fs::write(&conf, &src).unwrap();

    let r = with_file_limit(4096, || takeover::restore_in(&dir));

    assert!(r.is_err(), "la escritura debía fallar: {r:?}");
    assert_eq!(
        std::fs::read_to_string(&conf).unwrap(),
        src,
        "el fichero original debe quedar intacto"
    );
    let restos: Vec<_> = std::fs::read_dir(&dir)
        .unwrap()
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().contains("d00-tmp"))
        .collect();
    assert!(restos.is_empty(), "temporales sin borrar: {restos:?}");
    let _ = std::fs::remove_dir_all(&base);
}
