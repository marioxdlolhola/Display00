mod watch;

use display00_core::ipc::{Flavor, Hyprland};
use display00_core::settings::Settings;
use display00_core::{Monitor, config, lid, profiles, service};
use serde::Serialize;
use std::sync::Mutex;
use tauri::{AppHandle, Emitter, Manager, State};

#[derive(Serialize)]
struct ConfigPreview {
    lua: String,
    conf: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct LidStatus {
    /// Nombre de la pantalla interna (p. ej. `eDP-1`), si la hay.
    internal: Option<String>,
    /// `open` / `closed`, o `null` si el equipo no tiene tapa.
    lid: Option<&'static str>,
    enabled: bool,
    active: bool,
    /// La configuración de Hyprland ya tiene binds de tapa que pueden interferir.
    conflict: bool,
}

/// Monitores detectados por Hyprland.
#[tauri::command]
async fn get_monitors() -> Result<Vec<Monitor>, String> {
    physical_monitors()
}

/// Monitores reales (sin salidas virtuales), que son los que muestra la app.
pub(crate) fn physical_monitors() -> Result<Vec<Monitor>, String> {
    physical_monitors_of(&Hyprland::discover()?)
}

pub(crate) fn physical_monitors_of(hypr: &Hyprland) -> Result<Vec<Monitor>, String> {
    Ok(hypr
        .monitors()?
        .into_iter()
        .filter(|m| !m.is_virtual())
        .collect())
}

/// Genera (sin escribir nada) la configuración para la disposición indicada.
#[tauri::command]
fn preview_config(monitors: Vec<Monitor>) -> ConfigPreview {
    ConfigPreview {
        lua: config::to_lua(&monitors),
        conf: config::to_conf(&monitors),
    }
}

#[tauri::command]
async fn lid_status() -> Result<LidStatus, String> {
    let hypr = Hyprland::discover()?;
    let internal = hypr
        .monitors()?
        .into_iter()
        .find(|m| m.is_internal())
        .map(|m| m.name);
    let conflict = hypr
        .bind_keys()
        .map(|keys| keys.iter().any(|k| k.contains("Lid Switch")))
        .unwrap_or(false);
    Ok(LidStatus {
        internal,
        lid: lid::state().map(|l| match l {
            lid::Lid::Open => "open",
            lid::Lid::Closed => "closed",
        }),
        enabled: Settings::load().lid_mode,
        active: service::is_active(),
        conflict,
    })
}

/// Guarda los ajustes y arranca/para el daemon según haga falta. Si la unidad la gestiona
/// un paquete (o no hace falta el daemon) no se necesita localizar el binario.
fn store_settings(settings: &Settings) -> Result<(), String> {
    settings.save()?;
    let bin = service::find_daemon().ok();
    if bin.is_none() && settings.needs_daemon() && !service::is_managed() {
        return Err(service::find_daemon().unwrap_err());
    }
    service::sync(settings, bin.as_deref())
}

/// Activa o desactiva el modo tapa.
#[tauri::command]
async fn set_lid_mode(enabled: bool) -> Result<LidStatus, String> {
    let mut settings = Settings::load();
    settings.lid_mode = enabled;
    store_settings(&settings)?;
    lid_status().await
}

/// Activa o desactiva la autoconfiguración de monitores.
#[tauri::command]
async fn set_auto_configure(enabled: bool) -> Result<Settings, String> {
    let mut settings = Settings::load();
    settings.auto_configure = enabled;
    store_settings(&settings)?;
    Ok(settings)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct KnownMonitor {
    id: String,
    conf: profiles::MonitorConf,
    position: Option<profiles::Position>,
    connected: bool,
    profiles: usize,
}

/// Monitores recordados (los conectados primero).
#[tauri::command]
async fn known_monitors() -> Result<Vec<KnownMonitor>, String> {
    let db = profiles::Db::load().unwrap_or_default();
    let connected: Vec<String> = Hyprland::discover()
        .and_then(|h| h.monitors())
        .map(|ms| {
            profiles::physical(&ms)
                .into_iter()
                .map(|(id, _)| id)
                .collect()
        })
        .unwrap_or_default();
    let mut list: Vec<KnownMonitor> = db
        .monitors
        .iter()
        .map(|(id, conf)| KnownMonitor {
            id: id.clone(),
            conf: conf.clone(),
            position: db.positions.get(id).copied(),
            connected: connected.contains(id),
            profiles: db.profiles.values().filter(|p| p.contains_key(id)).count(),
        })
        .collect();
    list.sort_by_key(|k| (!k.connected, k.id.clone()));
    Ok(list)
}

/// Olvida un monitor: la próxima vez que se conecte se tratará como nuevo.
#[tauri::command]
async fn forget_monitor(id: String) -> Result<(), String> {
    let mut db = profiles::Db::load().unwrap_or_default();
    db.forget(&id);
    db.save()
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SystemInfo {
    flavor: Flavor,
    hyprland_version: String,
    include: config::IncludeStatus,
    lid_available: bool,
    /// `systemd` o `none`.
    service_manager: &'static str,
    /// La unidad la aporta un paquete o NixOS, no Display00.
    service_managed: bool,
    /// Comando de bloqueo sugerido por defecto en este sistema.
    lock_command: String,
}

/// Información del entorno para que la interfaz adapte avisos y opciones.
#[tauri::command]
async fn system_info() -> SystemInfo {
    let hypr = Hyprland::discover().ok();
    let include = config::include_status();
    let lock_command =
        if service::which("loginctl").is_none() && service::which("hyprlock").is_some() {
            "hyprlock"
        } else {
            "loginctl lock-session"
        };
    SystemInfo {
        flavor: hypr.as_ref().map_or(include.flavor, Hyprland::flavor),
        hyprland_version: hypr
            .and_then(|h| h.version())
            .unwrap_or_else(|| "desconocida".into()),
        include,
        lid_available: lid::available(),
        service_manager: service::service_manager(),
        service_managed: service::is_managed(),
        lock_command: lock_command.into(),
    }
}

/// Añade a la configuración de Hyprland la línea que carga los monitores guardados.
#[tauri::command]
async fn add_include() -> Result<(), String> {
    config::add_include()
}

#[tauri::command]
fn get_settings() -> Settings {
    Settings::load()
}

/// Guarda las opciones de bloqueo (los interruptores de funciones tienen sus propios
/// comandos, para no pisarlos con un estado antiguo de la interfaz).
#[tauri::command]
fn save_settings(settings: Settings) -> Result<Settings, String> {
    let mut current = Settings::load();
    current.lock_on_lid_close = settings.lock_on_lid_close;
    current.lock_command = settings.lock_command;
    current.save()?;
    Ok(current)
}

// ---------------------------------------------------------------------------
// Aplicar con confirmación (como Windows): si no se confirma en REVERT_SECS, el
// backend restaura la configuración anterior aunque la ventana no se vea.
// ---------------------------------------------------------------------------

const REVERT_SECS: u64 = 15;

#[derive(Default)]
struct Pending {
    id: u64,
    previous: Option<Vec<Monitor>>,
    applied: Option<Vec<Monitor>>,
}

type PendingState = Mutex<Pending>;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ApplyStarted {
    revert_in: u64,
}

#[tauri::command]
async fn apply_monitors(
    app: AppHandle,
    state: State<'_, PendingState>,
    monitors: Vec<Monitor>,
) -> Result<ApplyStarted, String> {
    let hypr = Hyprland::discover()?;
    // Sin salidas virtuales (no son reales y no hay que reescribirlas al revertir).
    let previous = physical_monitors_of(&hypr)?;
    config::apply(&hypr, &monitors)?;

    let id = {
        let mut p = state.lock().unwrap();
        // Si había otro cambio pendiente, se conserva su "anterior" original.
        let prev = p.previous.take().unwrap_or(previous);
        p.id += 1;
        p.previous = Some(prev);
        p.applied = Some(monitors);
        p.id
    };

    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_secs(REVERT_SECS));
        let state = app.state::<PendingState>();
        let mut p = state.lock().unwrap();
        if p.id != id {
            return; // confirmado, revertido o sustituido por otro cambio
        }
        if let Some(prev) = p.previous.take() {
            p.applied = None;
            let r = Hyprland::discover().and_then(|h| config::apply(&h, &prev));
            let _ = app.emit("apply-reverted", r.err());
        }
    });

    Ok(ApplyStarted {
        revert_in: REVERT_SECS,
    })
}

/// Confirma el cambio pendiente y lo guarda en disco. Devuelve la ruta del fichero.
#[tauri::command]
async fn confirm_apply(state: State<'_, PendingState>) -> Result<String, String> {
    let applied = {
        let mut p = state.lock().unwrap();
        p.id += 1;
        p.previous = None;
        p.applied.take()
    };
    let monitors = applied.ok_or("No hay cambios pendientes de confirmar")?;
    // Recordar esta configuración para este conjunto de monitores.
    let mut db = profiles::Db::load().unwrap_or_default();
    db.remember(&monitors);
    db.save()?;
    let path = config::save(&monitors)?;
    Ok(path.display().to_string())
}

/// Deshace el cambio pendiente ahora mismo.
#[tauri::command]
async fn revert_apply(state: State<'_, PendingState>) -> Result<(), String> {
    let prev = {
        let mut p = state.lock().unwrap();
        p.id += 1;
        p.applied = None;
        p.previous.take()
    };
    match prev {
        Some(prev) => config::apply(&Hyprland::discover()?, &prev),
        None => Ok(()),
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .manage(PendingState::default())
        .setup(|app| {
            watch::spawn(app.handle().clone());
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_monitors,
            preview_config,
            lid_status,
            set_lid_mode,
            get_settings,
            save_settings,
            apply_monitors,
            confirm_apply,
            revert_apply,
            set_auto_configure,
            known_monitors,
            forget_monitor,
            system_info,
            add_include
        ])
        .run(tauri::generate_context!())
        .expect("error al iniciar Display00");
}
