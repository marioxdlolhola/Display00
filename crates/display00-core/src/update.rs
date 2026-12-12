//! Actualizaciones automáticas: detección del tipo de instalación, consulta de la última
//! versión en GitHub, verificación (firma minisign de `SHA256SUMS` + sha256) e instalación.
//!
//! Sin dependencias HTTP: se usa `curl` (o `wget`). La firma es obligatoria.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::OnceLock;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::service;

const REPO: &str = "marioxdlolhola/Display00";
const PUBKEY: &str = include_str!("../../../packaging/minisign.pub");
const CHECK_EVERY: u64 = 3600;
/// Error de [`install`] cuando ya no hay nada que instalar (no es un fallo real).
pub const UP_TO_DATE: &str = "ya está al día";
pub const CURRENT: &str = env!("CARGO_PKG_VERSION");

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum InstallKind {
    Deb,
    Rpm,
    AppImage,
    /// install.sh / tarball en `~/.local` o `/usr/local`.
    Local,
    Pacman,
    Nix,
    /// Compilado desde el árbol de fuentes o desconocido.
    Dev,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateStatus {
    pub current: String,
    pub latest: Option<String>,
    pub available: bool,
    pub kind: InstallKind,
    /// Display00 puede instalar la actualización por sí mismo.
    pub automatic: bool,
    pub instructions: Option<String>,
    pub last_check: Option<u64>,
    pub error: Option<String>,
}

// ---------------------------------------------------------------------------
// Lógica pura
// ---------------------------------------------------------------------------

pub fn parse_version(s: &str) -> Option<(u32, u32, u32)> {
    let s = s.trim();
    let s = s.strip_prefix('v').unwrap_or(s);
    let core = s.split(['-', '+']).next()?;
    let mut it = core.split('.');
    let a = it.next()?.parse().ok()?;
    let b = it.next()?.parse().ok()?;
    let c = it.next()?.parse().ok()?;
    it.next().is_none().then_some((a, b, c))
}

/// ¿Lleva sufijo de preversión (`0.5.0-rc.1`)? Una versión final es posterior a sus
/// preversiones.
fn is_prerelease(s: &str) -> bool {
    s.trim()
        .split('+')
        .next()
        .is_some_and(|core| core.contains('-'))
}

pub fn is_newer(latest: &str, current: &str) -> bool {
    match (parse_version(latest), parse_version(current)) {
        (Some(l), Some(c)) => l > c || (l == c && is_prerelease(current) && !is_prerelease(latest)),
        _ => false,
    }
}

pub fn asset_name(kind: InstallKind, version: &str) -> Option<String> {
    let v = version.trim().trim_start_matches('v');
    match kind {
        InstallKind::Deb => Some(format!("Display00_{v}_amd64.deb")),
        InstallKind::Rpm => Some(format!("Display00-{v}-1.x86_64.rpm")),
        InstallKind::AppImage => Some(format!("Display00_{v}_amd64.AppImage")),
        InstallKind::Local => Some(format!("display00-{v}-linux-x86_64.tar.gz")),
        InstallKind::Pacman | InstallKind::Nix | InstallKind::Dev => None,
    }
}

/// Líneas `hash  fichero` (con `*` opcional de modo binario).
pub fn parse_sums(text: &str) -> Vec<(String, String)> {
    text.lines()
        .filter_map(|l| {
            let (hash, file) = l.trim().split_once(char::is_whitespace)?;
            let file = file.trim_start().trim_start_matches('*');
            (hash.len() == 64 && hash.bytes().all(|b| b.is_ascii_hexdigit()) && !file.is_empty())
                .then(|| (file.to_string(), hash.to_ascii_lowercase()))
        })
        .collect()
}

/// Verifica la firma minisign de `sums`. `pubkey` es el contenido del fichero `.pub`
/// (o solo su línea base64).
pub fn verify_sums_signature(sums: &[u8], sig: &str, pubkey: &str) -> Result<(), String> {
    let b64 = pubkey
        .lines()
        .map(str::trim)
        .rfind(|l| !l.is_empty() && !l.starts_with("untrusted comment"))
        .ok_or("clave pública vacía")?;
    let pk = minisign_verify::PublicKey::from_base64(b64)
        .map_err(|e| format!("clave pública no válida: {e}"))?;
    let sig =
        minisign_verify::Signature::decode(sig).map_err(|e| format!("firma no válida: {e}"))?;
    pk.verify(sums, &sig, false)
        .map_err(|e| format!("la firma no coincide: {e}"))
}

fn instructions_for(kind: InstallKind) -> Option<String> {
    match kind {
        InstallKind::Pacman => {
            Some("Actualiza con tu gestor de AUR (yay -Syu) o recompila con makepkg".into())
        }
        InstallKind::Nix => Some("nix flake update / nixos-rebuild".into()),
        InstallKind::Dev => Some(
            "Actualiza con el gestor de paquetes de tu distro, o con git pull y recompilando"
                .into(),
        ),
        _ => None,
    }
}

fn is_automatic(kind: InstallKind) -> bool {
    matches!(
        kind,
        InstallKind::Deb | InstallKind::Rpm | InstallKind::AppImage | InstallKind::Local
    ) && std::env::consts::ARCH == "x86_64"
        // Los binarios publicados enlazan con glibc: no funcionarían en musl (Alpine, Void-musl).
        && !cfg!(target_env = "musl")
}

/// glibc mínima de los binarios publicados (se compilan en Ubuntu 22.04).
const MIN_GLIBC: (u32, u32) = (2, 35);

/// Versión de glibc de `getconf GNU_LIBC_VERSION` (`glibc 2.39`).
fn parse_glibc(text: &str) -> Option<(u32, u32)> {
    let v = text.trim().strip_prefix("glibc")?.trim();
    let mut it = v.split('.');
    Some((it.next()?.parse().ok()?, it.next()?.parse().ok()?))
}

/// Falla si el sistema tiene una glibc demasiado antigua para los binarios publicados:
/// instalarlos dejaría la app sin arrancar. Si no se puede averiguar, se continúa.
fn check_glibc() -> Result<(), String> {
    let out = Command::new("getconf")
        .arg("GNU_LIBC_VERSION")
        .stdin(Stdio::null())
        .output()
        .ok();
    let found = out
        .and_then(|o| parse_glibc(&String::from_utf8_lossy(&o.stdout)))
        .filter(|&g| g < MIN_GLIBC);
    match found {
        Some((a, b)) => Err(format!(
            "glibc {a}.{b} es demasiado antigua (se necesita {}.{} o superior): \
             no se instala la actualización",
            MIN_GLIBC.0, MIN_GLIBC.1
        )),
        None => Ok(()),
    }
}

fn build_status(
    kind: InstallKind,
    latest: Option<String>,
    last_check: Option<u64>,
    error: Option<String>,
) -> UpdateStatus {
    let available = latest.as_deref().is_some_and(|l| is_newer(l, CURRENT));
    UpdateStatus {
        current: CURRENT.into(),
        available,
        latest,
        kind,
        automatic: is_automatic(kind),
        instructions: instructions_for(kind),
        last_check,
        error,
    }
}

// ---------------------------------------------------------------------------
// Detección
// ---------------------------------------------------------------------------

fn home() -> PathBuf {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_default()
}

/// Ruta del ejecutable actual. Si el fichero fue sustituido mientras corría (paquete
/// actualizado), Linux añade " (deleted)": se quita para poder seguir identificándolo.
fn current_exe() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    Some(strip_deleted(&exe))
}

fn strip_deleted(p: &Path) -> PathBuf {
    use std::os::unix::ffi::{OsStrExt, OsStringExt};
    p.as_os_str()
        .as_bytes()
        .strip_suffix(b" (deleted)")
        .map_or_else(
            || p.to_path_buf(),
            |b| PathBuf::from(std::ffi::OsString::from_vec(b.to_vec())),
        )
}

fn ok(cmd: &str, args: &[&str]) -> bool {
    Command::new(cmd)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

/// Contenido del marcador `share/display00/install-kind`: `local` (install.sh con
/// binarios) o `appimage` (install.sh --appimage). Solo `local` es una instalación
/// actualizable con el tarball; un AppImage nunca debe recibirlo.
pub fn marker_kind(text: &str) -> Option<InstallKind> {
    match text.trim() {
        "local" => Some(InstallKind::Local),
        "appimage" => Some(InstallKind::AppImage),
        _ => None,
    }
}

/// Prefijo de una instalación `local` entre `candidates` (marcador `local`).
fn local_prefix_in(
    candidates: &[PathBuf],
    user: &Path,
    exe: &Path,
    copy: &Path,
) -> Option<PathBuf> {
    candidates.iter().find_map(|p| {
        let kind = std::fs::read_to_string(p.join("share/display00/install-kind"))
            .ok()
            .and_then(|t| marker_kind(&t));
        (kind == Some(InstallKind::Local) && (exe.starts_with(p) || (p == user && exe == copy)))
            .then(|| p.clone())
    })
}

fn local_prefix() -> Option<PathBuf> {
    let exe = current_exe()?;
    let user = home().join(".local");
    local_prefix_in(
        &[user.clone(), PathBuf::from("/usr/local")],
        &user,
        &exe,
        &service::installed_binary(),
    )
}

/// AppImage en uso: `$APPIMAGE`, o (para el daemon copiado) el que dejó anotado la app.
fn appimage_path() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("APPIMAGE").filter(|v| !v.is_empty()) {
        return Some(PathBuf::from(p));
    }
    if current_exe()? != service::installed_binary() {
        return None;
    }
    let p = PathBuf::from(
        std::fs::read_to_string(service::appimage_marker())
            .ok()?
            .trim(),
    );
    p.is_file().then_some(p)
}

pub fn detect_install_kind() -> InstallKind {
    if appimage_path().is_some() {
        return InstallKind::AppImage;
    }
    let Some(exe) = current_exe() else {
        return InstallKind::Dev;
    };
    if exe.starts_with("/nix/store") {
        return InstallKind::Nix;
    }
    if local_prefix().is_some() {
        return InstallKind::Local;
    }
    // `dpkg -S` / `rpm -qf` son lentos y el resultado no cambia mientras corre el proceso.
    static PKG: OnceLock<InstallKind> = OnceLock::new();
    *PKG.get_or_init(|| {
        let e = exe.to_string_lossy();
        if ok("dpkg", &["-S", &e]) {
            InstallKind::Deb
        } else if ok("rpm", &["-qf", &e]) {
            InstallKind::Rpm
        } else if ok("pacman", &["-Qo", &e]) {
            InstallKind::Pacman
        } else {
            InstallKind::Dev
        }
    })
}

/// ¿La instalación `local` vive en `/usr/local` (requiere root)?
pub fn local_is_system() -> bool {
    local_prefix().is_some_and(|p| p == Path::new("/usr/local"))
}

fn is_root() -> bool {
    use std::os::unix::fs::MetadataExt;
    std::fs::metadata("/proc/self").is_ok_and(|m| m.uid() == 0)
}

// ---------------------------------------------------------------------------
// Estado en disco (limita las consultas a una por hora)
// ---------------------------------------------------------------------------

#[derive(Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct State {
    last_check: Option<u64>,
    latest: Option<String>,
    /// Último intento fallido y su motivo: evita machacar la API de GitHub (límite de
    /// consultas) o la red caída reintentando en cada llamada.
    last_error_at: Option<u64>,
    last_error: Option<String>,
}

/// Espera tras un intento fallido antes de volver a consultar.
const RETRY_AFTER_ERROR: u64 = 900;

fn state_path() -> PathBuf {
    std::env::var_os("XDG_STATE_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| home().join(".local/state"))
        .join("display00/update.json")
}

fn load_state() -> State {
    std::fs::read_to_string(state_path())
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

fn save_state(s: &State) {
    let p = state_path();
    if let Some(d) = p.parent() {
        let _ = std::fs::create_dir_all(d);
    }
    if let Ok(json) = serde_json::to_string_pretty(s) {
        // Escritura atómica (app y daemon pueden coincidir; nombre temporal propio).
        let tmp = p.with_extension(format!("json.{}.new", std::process::id()));
        if std::fs::write(&tmp, json).is_ok() && std::fs::rename(&tmp, &p).is_err() {
            let _ = std::fs::remove_file(&tmp);
        }
    }
}

fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// Estado según lo último consultado, sin red. `None` si nunca se ha consultado.
pub fn cached() -> Option<UpdateStatus> {
    let s = load_state();
    s.last_check?;
    Some(build_status(
        detect_install_kind(),
        s.latest,
        s.last_check,
        None,
    ))
}

/// ¿Una consulta hecha en `last` sigue vigente en `now`? Una marca en el futuro (reloj
/// desajustado) no cuenta: si no, no se volvería a consultar hasta alcanzarla.
fn is_fresh(last: u64, now: u64) -> bool {
    last <= now && now - last < CHECK_EVERY
}

/// Consulta como mucho cada hora; entre medias devuelve lo guardado.
pub fn check() -> Result<UpdateStatus, String> {
    let s = load_state();
    if s.last_check.is_some_and(|t| is_fresh(t, now()))
        && let Some(c) = cached()
    {
        return Ok(c);
    }
    let t = now();
    if let (Some(at), Some(err)) = (s.last_error_at, s.last_error.clone())
        && at <= t
        && t - at < RETRY_AFTER_ERROR
    {
        return Ok(build_status(
            detect_install_kind(),
            s.latest,
            s.last_check,
            Some(err),
        ));
    }
    check_now()
}

/// Consulta a GitHub ahora mismo. Un fallo de red no es un `Err`: queda en `error`.
pub fn check_now() -> Result<UpdateStatus, String> {
    let kind = detect_install_kind();
    match latest_release() {
        // Publicada pero aún sin todos los ficheros: se ignora hasta la próxima consulta.
        Ok(rel) if !rel.is_complete() => {
            let s = load_state();
            let t = now();
            save_state(&State {
                last_check: Some(t),
                latest: s.latest.clone(),
                ..State::default()
            });
            Ok(build_status(kind, s.latest, Some(t), None))
        }
        Ok(rel) => {
            let v = rel.version();
            let t = now();
            save_state(&State {
                last_check: Some(t),
                latest: Some(v.clone()),
                ..State::default()
            });
            Ok(build_status(kind, Some(v), Some(t), None))
        }
        Err(e) => {
            let s = load_state();
            save_state(&State {
                last_error_at: Some(now()),
                last_error: Some(e.clone()),
                ..s
            });
            let s = load_state();
            Ok(build_status(kind, s.latest, s.last_check, Some(e)))
        }
    }
}

// ---------------------------------------------------------------------------
// Red
// ---------------------------------------------------------------------------

#[derive(Deserialize)]
struct Asset {
    name: String,
    browser_download_url: String,
}

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    #[serde(default)]
    assets: Vec<Asset>,
}

impl Release {
    /// Versión canónica `X.Y.Z` (nunca texto libre del tag: acaba en rutas y nombres).
    fn version(&self) -> String {
        parse_version(&self.tag_name).map_or_else(String::new, |(a, b, c)| format!("{a}.{b}.{c}"))
    }
    /// ¿Ya están subidos la suma y su firma? Mientras el flujo de publicación sube los
    /// ficheros, la versión existe pero aún no es instalable.
    fn is_complete(&self) -> bool {
        self.url("SHA256SUMS").is_some() && self.url("SHA256SUMS.minisig").is_some()
    }
    fn url(&self, name: &str) -> Option<&str> {
        self.assets
            .iter()
            .find(|a| a.name == name)
            .map(|a| a.browser_download_url.as_str())
    }
}

fn run_ok(mut c: Command) -> bool {
    c.stdin(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

/// Texto de error para un código HTTP de GitHub.
fn http_error(code: u32, url: &str) -> String {
    match code {
        403 | 429 => "GitHub limita las consultas desde esta red (límite de la API); \
                      se reintentará más tarde"
            .into(),
        404 => format!("no existe {url} (¿aún no hay versiones publicadas?)"),
        c => format!("GitHub respondió HTTP {c} para {url}"),
    }
}

const NET_HINT: &str = "¿sin red, proxy sin configurar (https_proxy), reloj desajustado \
                        o sin curl/wget?";

fn http_get(url: &str) -> Result<Vec<u8>, String> {
    // `-q` (primero): ignora ~/.curlrc. Se pide el código HTTP para distinguir el límite de
    // consultas de GitHub de una caída de red.
    let curl = Command::new("curl")
        .args([
            "-q",
            "-sSL",
            "--proto",
            "=https",
            "--proto-redir",
            "=https",
            "--connect-timeout",
            "10",
            "--max-time",
            "30",
            "--max-filesize",
            "10485760",
            "-A",
            "Display00-updater",
            "-H",
            "Cache-Control: no-cache",
            "-w",
            "\n%{http_code}",
            url,
        ])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output();
    let curl_ran = curl.is_ok();
    if let Ok(mut o) = curl
        && let Some(nl) = o.stdout.iter().rposition(|&b| b == b'\n')
    {
        let code: u32 = String::from_utf8_lossy(&o.stdout[nl + 1..])
            .trim()
            .parse()
            .unwrap_or(0);
        if o.status.success() && (200..300).contains(&code) {
            o.stdout.truncate(nl);
            return Ok(o.stdout);
        }
        if code >= 400 {
            return Err(http_error(code, url));
        }
    }
    // wget solo si no hay curl: si curl falló (red, tamaño máximo superado...), wget no
    // aporta nada y no tiene límite de tamaño (todo el cuerpo acabaría en memoria).
    if curl_ran {
        return Err(format!("no se pudo descargar {url} ({NET_HINT})"));
    }
    let wget = Command::new("wget")
        .args([
            "-qO-",
            "-T",
            "30",
            "--https-only",
            "-U",
            "Display00-updater",
            "--header=Cache-Control: no-cache",
            url,
        ])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output();
    match wget {
        Ok(o) if o.status.success() => Ok(o.stdout),
        _ => Err(format!("no se pudo descargar {url} ({NET_HINT})")),
    }
}

fn download(url: &str, dest: &Path) -> Result<(), String> {
    let mut c = Command::new("curl");
    c.args([
        "-q",
        "-fsSL",
        "--proto",
        "=https",
        "--proto-redir",
        "=https",
        "--connect-timeout",
        "15",
        "--retry",
        "2",
        // Conexiones lentas pero vivas pueden tardar; solo se aborta si se atasca.
        "--speed-limit",
        "1024",
        "--speed-time",
        "60",
        "--max-time",
        "3600",
        "-A",
        "Display00-updater",
        "-o",
    ])
    .arg(dest)
    .arg(url);
    if run_ok(c) {
        return Ok(());
    }
    let mut w = Command::new("wget");
    w.args([
        "-q",
        "-T",
        "60",
        "--https-only",
        "-U",
        "Display00-updater",
        "-O",
    ])
    .arg(dest)
    .arg(url);
    if run_ok(w) {
        Ok(())
    } else {
        Err(format!("no se pudo descargar {url} ({NET_HINT})"))
    }
}

fn latest_release() -> Result<Release, String> {
    let body = http_get(&format!(
        "https://api.github.com/repos/{REPO}/releases/latest"
    ))?;
    let rel: Release = serde_json::from_slice(&body).map_err(|e| {
        format!("respuesta de GitHub no válida ({e}); ¿portal cautivo o proxy que devuelve HTML?")
    })?;
    parse_version(&rel.tag_name).ok_or("etiqueta de versión no válida")?;
    Ok(rel)
}

// ---------------------------------------------------------------------------
// Instalación
// ---------------------------------------------------------------------------

fn sha256_file(p: &Path) -> Result<String, String> {
    use std::io::Read;
    let mut f = std::fs::File::open(p).map_err(|e| e.to_string())?;
    let mut h = Sha256::new();
    let mut buf = [0u8; 65536];
    loop {
        let n = f.read(&mut buf).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Ok(h.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

fn work_dir() -> PathBuf {
    std::env::var_os("XDG_CACHE_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| home().join(".cache"))
        .join("display00/update")
}

/// Borra lo que dejaron instalaciones anteriores (el `install.sh` de una instalación local
/// reinicia el daemon que lo lanzó, así que su limpieza final nunca llega a ejecutarse).
/// Se llama con el bloqueo tomado: no hay otra instalación usando estas carpetas.
fn clean_work_dir(root: &Path) {
    for e in std::fs::read_dir(root).into_iter().flatten().flatten() {
        if e.file_type().is_ok_and(|t| t.is_dir()) {
            let _ = std::fs::remove_dir_all(e.path());
        }
    }
}

/// Crea (vacío) un directorio solo accesible por el usuario actual.
fn private_dir(dir: &Path) -> Result<PathBuf, String> {
    use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
    let _ = std::fs::remove_dir_all(dir);
    std::fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(dir)
        .map_err(|e| format!("no se pudo crear {}: {e}", dir.display()))?;
    // `recursive` con modo ya existente en los padres: asegurar el directorio final y su padre.
    for d in [dir, dir.parent().unwrap_or(dir)] {
        let _ = std::fs::set_permissions(d, std::fs::Permissions::from_mode(0o700));
    }
    Ok(dir.to_path_buf())
}

fn run(mut c: Command, what: &str) -> Result<(), String> {
    let out = c
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("{what}: {e}"))?;
    if out.status.success() {
        Ok(())
    } else {
        Err(format!(
            "{what} falló: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        ))
    }
}

/// Ejecuta como root: directamente si ya lo somos, con `pkexec` si no. `None` si haría
/// falta `pkexec` y no se permite (el daemon nunca pide contraseña).
fn as_root(prog: &str, args: &[&str], prompt: bool) -> Option<Command> {
    Some(if is_root() {
        let mut c = Command::new(prog);
        c.args(args).env("DEBIAN_FRONTEND", "noninteractive");
        c
    } else {
        if !prompt {
            return None;
        }
        // pkexec limpia el entorno: `env` fija el modo no interactivo de apt/debconf.
        let mut c = Command::new("pkexec");
        c.args(["env", "DEBIAN_FRONTEND=noninteractive", prog])
            .args(args);
        c
    })
}

fn run_as_root(prog: &str, args: &[&str], prompt: bool) -> Result<(), String> {
    let c = as_root(prog, args, prompt)
        .ok_or("se necesitan permisos de administrador (actualiza desde la aplicación)")?;
    if !is_root() && service::which("pkexec").is_none() {
        return Err("falta pkexec (polkit): instala polkit o actualiza a mano con sudo".into());
    }
    run(c, prog).map_err(|e| {
        if is_root() {
            e
        } else {
            // pkexec sin agente de polkit (sesión sin autenticador) devuelve 126/127.
            format!("{e} (¿hay un agente de polkit en ejecución? Si no, actualiza a mano con sudo)")
        }
    })
}

fn install_package(kind: InstallKind, file: &Path, prompt: bool) -> Result<(), String> {
    let f = file.to_string_lossy().into_owned();
    if kind == InstallKind::Deb {
        // Con apt-get no se recurre a `dpkg -i`: sin las dependencias dejaría el paquete a
        // medio configurar.
        if service::which("apt-get").is_some() {
            return run_as_root("apt-get", &["install", "-y", &f], prompt);
        }
        return run_as_root("dpkg", &["-i", &f], prompt);
    }
    if service::which("dnf").is_some() {
        run_as_root("dnf", &["install", "-y", &f], prompt)
    } else if service::which("zypper").is_some() {
        // El rpm no está firmado por GPG: su integridad ya la garantiza la firma minisign
        // de SHA256SUMS + el sha256 comprobado antes.
        run_as_root(
            "zypper",
            &["--non-interactive", "install", "--allow-unsigned-rpm", &f],
            prompt,
        )
    } else {
        run_as_root("rpm", &["-U", &f], prompt)
    }
}

fn install_appimage(file: &Path) -> Result<(), String> {
    use std::os::unix::fs::PermissionsExt;
    let target = appimage_path().ok_or("no se conoce la ruta del AppImage")?;
    let tmp = target.with_extension("AppImage.new");
    let staged = std::fs::copy(file, &tmp)
        .map_err(|e| format!("no se pudo copiar el AppImage: {e}"))
        .and_then(|_| {
            std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o755))
                .map_err(|e| e.to_string())
        })
        .and_then(|()| std::fs::rename(&tmp, &target).map_err(|e| e.to_string()));
    if let Err(e) = staged {
        // Disco lleno, sin permisos...: no dejar un AppImage a medias.
        let _ = std::fs::remove_file(&tmp);
        return Err(e);
    }
    // El daemon instalado es una copia: que la app nueva la refresque y lo reinicie.
    if let Ok(mut child) = Command::new(&target)
        .arg("--install-daemon")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    {
        // Recoger al hijo para no dejar un zombi en el daemon.
        std::thread::spawn(move || child.wait());
    }
    Ok(())
}

fn install_local(tarball: &Path, dir: &Path, prompt: bool) -> Result<(), String> {
    let out = dir.join("extract");
    let _ = std::fs::remove_dir_all(&out);
    std::fs::create_dir_all(&out).map_err(|e| e.to_string())?;
    let mut tar = Command::new("tar");
    tar.args(["--no-same-owner", "-xzf"])
        .arg(tarball)
        .arg("-C")
        .arg(&out);
    run(tar, "tar")?;
    let script = [out.join("install.sh")]
        .into_iter()
        .chain(
            std::fs::read_dir(&out)
                .into_iter()
                .flatten()
                .flatten()
                .map(|e| e.path().join("install.sh")),
        )
        .find(|p| p.is_file())
        .ok_or("el paquete no contiene install.sh")?;
    let mut args = vec![script.to_string_lossy().into_owned()];
    if local_is_system() {
        args.push("--system".into());
    }
    args.extend(["--yes".into(), "--no-deps".into()]);
    let refs: Vec<&str> = args.iter().map(String::as_str).collect();
    // Con `--system` el propio script usa sudo; desde la app se prefiere pkexec.
    if local_is_system() && !is_root() {
        run_as_root("bash", &refs, prompt)
    } else {
        run(
            {
                let mut c = Command::new("bash");
                c.args(&refs);
                c
            },
            "install.sh",
        )
    }
}

/// Bloqueo entre instalaciones (app y daemon pueden actualizar a la vez y se pisarían el
/// directorio de trabajo). Fichero con el pid; uno huérfano (proceso muerto) se recupera.
struct InstallLock(PathBuf);

impl InstallLock {
    fn acquire(dir: &Path) -> Result<Self, String> {
        use std::io::Write;
        let _ = std::fs::create_dir_all(dir);
        let path = dir.join("install.lock");
        for _ in 0..2 {
            match std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&path)
            {
                Ok(mut f) => {
                    let _ = write!(f, "{}", std::process::id());
                    return Ok(Self(path));
                }
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                    // Vivo = el pid existe, es de Display00 (no un pid reutilizado por otro
                    // programa) y el bloqueo no es de hace horas.
                    let old = std::fs::metadata(&path)
                        .and_then(|m| m.modified())
                        .ok()
                        .and_then(|t| t.elapsed().ok())
                        .is_some_and(|d| d.as_secs() > 3 * 3600);
                    let alive = !old
                        && std::fs::read_to_string(&path)
                            .ok()
                            .and_then(|t| t.trim().parse::<u32>().ok())
                            .is_some_and(|pid| {
                                std::fs::read_to_string(format!("/proc/{pid}/comm"))
                                    .is_ok_and(|c| c.trim_start().starts_with("display00"))
                            });
                    if alive {
                        return Err("ya hay otra actualización en curso".into());
                    }
                    let _ = std::fs::remove_file(&path);
                }
                Err(e) => return Err(format!("no se pudo bloquear la actualización: {e}")),
            }
        }
        Err("ya hay otra actualización en curso".into())
    }
}

impl Drop for InstallLock {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

/// Descarga, verifica (firma + sha256) e instala la última versión. `prompt`: permitir
/// pedir permisos con `pkexec` (solo cuando lo inicia el usuario desde la interfaz).
pub fn install(status: &UpdateStatus, prompt: bool) -> Result<(), String> {
    let kind = status.kind;
    if let Some(i) = instructions_for(kind) {
        return Err(i);
    }
    if !is_automatic(kind) {
        return Err("Este sistema no admite actualización automática".into());
    }
    check_glibc()?;
    let rel = latest_release()?;
    let version = rel.version();
    if version.is_empty() {
        return Err("etiqueta de versión no válida".into());
    }
    if !is_newer(&version, CURRENT) {
        return Err(UP_TO_DATE.into());
    }
    let name = asset_name(kind, &version).ok_or("tipo de instalación no actualizable")?;
    let asset_url = rel
        .url(&name)
        .ok_or_else(|| format!("la versión {version} no incluye {name}"))?;
    let sums_url = rel
        .url("SHA256SUMS")
        .ok_or("la versión no incluye SHA256SUMS")?;
    let sig_url = rel
        .url("SHA256SUMS.minisig")
        .ok_or("versión sin firma, no se instala")?;

    let _lock = InstallLock::acquire(&work_dir())?;
    clean_work_dir(&work_dir());
    let dir = private_dir(&work_dir().join(&version))?;
    let result = (|| {
        let sums = http_get(sums_url)?;
        let sig = String::from_utf8(http_get(sig_url)?).map_err(|_| "firma no válida")?;
        verify_sums_signature(&sums, &sig, PUBKEY)?;
        let expected = parse_sums(&String::from_utf8_lossy(&sums))
            .into_iter()
            .find(|(f, _)| *f == name)
            .map(|(_, h)| h)
            .ok_or_else(|| format!("{name} no figura en SHA256SUMS"))?;
        let file = dir.join(&name);
        download(asset_url, &file)?;
        if sha256_file(&file)? != expected {
            return Err("el sha256 de la descarga no coincide, no se instala".into());
        }
        match kind {
            InstallKind::AppImage => install_appimage(&file),
            InstallKind::Local => install_local(&file, &dir, prompt),
            _ => install_package(kind, &file, prompt),
        }
    })();
    // El AppImage nuevo ya está movido; el resto se limpia siempre.
    let _ = std::fs::remove_dir_all(&dir);
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn limpia_restos_de_instalaciones_anteriores() {
        let root = std::env::temp_dir().join(format!("d00-upd-clean-{}", std::process::id()));
        for v in ["0.4.1/extract", "0.4.2"] {
            std::fs::create_dir_all(root.join(v)).unwrap();
        }
        std::fs::write(root.join("0.4.1/x.tar.gz"), "x").unwrap();
        std::fs::write(root.join("install.lock"), "1").unwrap();
        clean_work_dir(&root);
        let left: Vec<String> = std::fs::read_dir(&root)
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(left, ["install.lock"]);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn versiones() {
        assert_eq!(parse_version("v0.3.0"), Some((0, 3, 0)));
        assert_eq!(parse_version("1.20.3"), Some((1, 20, 3)));
        assert_eq!(parse_version("1.2"), None);
        assert!(is_newer("v0.10.0", "0.9.9"));
        assert!(!is_newer("0.3.0", "0.3.0"));
        assert!(!is_newer("basura", "0.3.0"));
    }

    #[test]
    fn preversiones() {
        assert!(is_newer("0.5.0", "0.5.0-rc.1"));
        assert!(!is_newer("0.5.0-rc.2", "0.5.0"));
        assert!(!is_newer("0.5.0-rc.2", "0.5.0-rc.1"));
        assert!(is_newer("0.5.1", "0.5.0-rc.1"));
    }

    #[test]
    fn glibc() {
        assert_eq!(parse_glibc("glibc 2.39\n"), Some((2, 39)));
        assert_eq!(parse_glibc("musl"), None);
        assert!(parse_glibc("glibc 2.31").is_some_and(|g| g < MIN_GLIBC));
    }

    #[test]
    fn errores_http() {
        assert!(http_error(403, "u").contains("límite"));
        assert!(http_error(404, "u").contains("publicadas"));
        assert!(http_error(500, "u").contains("500"));
    }

    #[test]
    fn nombres() {
        assert_eq!(
            asset_name(InstallKind::Rpm, "v0.3.1").as_deref(),
            Some("Display00-0.3.1-1.x86_64.rpm")
        );
        assert_eq!(
            asset_name(InstallKind::Local, "0.3.1").as_deref(),
            Some("display00-0.3.1-linux-x86_64.tar.gz")
        );
        assert_eq!(asset_name(InstallKind::Nix, "0.3.1"), None);
    }

    #[test]
    fn sumas() {
        let h = "a".repeat(64);
        let t = format!("{h}  x.deb\n{}  *y.rpm\nmal  z\n", "B".repeat(64));
        let v = parse_sums(&t);
        assert_eq!(v.len(), 2);
        assert_eq!(v[0], ("x.deb".into(), h));
        assert_eq!(v[1], ("y.rpm".into(), "b".repeat(64)));
    }

    #[test]
    fn firma_invalida() {
        assert!(verify_sums_signature(b"x", "no es firma", PUBKEY).is_err());
    }

    #[test]
    fn version_del_tag_es_canonica() {
        let r = Release {
            tag_name: "v0.5.0-../../etc".into(),
            assets: vec![],
        };
        assert_eq!(r.version(), "0.5.0");
        let r = Release {
            tag_name: "basura".into(),
            assets: vec![],
        };
        assert_eq!(r.version(), "");
    }

    #[test]
    fn marcador_appimage_no_es_local() {
        assert_eq!(marker_kind("local\n"), Some(InstallKind::Local));
        assert_eq!(marker_kind("appimage\n"), Some(InstallKind::AppImage));
        assert_eq!(marker_kind("otro"), None);
        let d = std::env::temp_dir().join(format!("d00-marker-{}", std::process::id()));
        let p = d.join("share/display00");
        std::fs::create_dir_all(&p).unwrap();
        let exe = d.join("bin/display00");
        let none = PathBuf::from("/nonexistent");
        std::fs::write(p.join("install-kind"), "appimage\n").unwrap();
        assert_eq!(
            local_prefix_in(std::slice::from_ref(&d), &none, &exe, &none),
            None
        );
        std::fs::write(p.join("install-kind"), "local\n").unwrap();
        assert_eq!(
            local_prefix_in(std::slice::from_ref(&d), &none, &exe, &none),
            Some(d.clone())
        );
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn exe_borrado() {
        assert_eq!(
            strip_deleted(Path::new("/usr/bin/display00d (deleted)")),
            PathBuf::from("/usr/bin/display00d")
        );
        assert_eq!(
            strip_deleted(Path::new("/usr/bin/display00d")),
            PathBuf::from("/usr/bin/display00d")
        );
    }

    #[test]
    fn frescura() {
        assert!(is_fresh(1000, 1000 + CHECK_EVERY - 1));
        assert!(!is_fresh(1000, 1000 + CHECK_EVERY));
        // Marca en el futuro (reloj desajustado): no vale.
        assert!(!is_fresh(5000, 1000));
    }

    #[test]
    fn release_completa() {
        let a = |n: &str| Asset {
            name: n.into(),
            browser_download_url: format!("https://x/{n}"),
        };
        let mut r = Release {
            tag_name: "v1.0.0".into(),
            assets: vec![a("SHA256SUMS")],
        };
        assert!(!r.is_complete());
        r.assets.push(a("SHA256SUMS.minisig"));
        assert!(r.is_complete());
    }

    #[test]
    fn bloqueo_exclusivo_y_huerfano() {
        let d = std::env::temp_dir().join(format!("d00-lock-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let l = InstallLock::acquire(&d).unwrap();
        assert!(InstallLock::acquire(&d).is_err());
        drop(l);
        assert!(InstallLock::acquire(&d).is_ok());
        // Bloqueo de un proceso que ya no existe: se recupera.
        std::fs::write(d.join("install.lock"), "4194999").unwrap();
        assert!(InstallLock::acquire(&d).is_ok());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn clave_embebida_valida() {
        assert!(minisign_verify::PublicKey::from_base64(PUBKEY.lines().nth(1).unwrap()).is_ok());
    }
}
