//! Ajustes de Display00 (`~/.config/display00/settings.json`), compartidos entre la app
//! y el daemon. El daemon los relee cuando los necesita, así que los cambios se aplican
//! sin reiniciarlo.

use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::SystemTime;

type Stamp = Option<(SystemTime, u64)>;

/// Última versión leída, con la marca (mtime, tamaño) del fichero del que salió.
static CACHE: Mutex<Option<(Stamp, Settings)>> = Mutex::new(None);

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    /// Modo tapa: desactivar la pantalla interna al cerrar la tapa con un externo.
    pub lid_mode: bool,
    /// Recordar la configuración de cada monitor y aplicar la mejor a los nuevos.
    pub auto_configure: bool,
    /// Bloquear la sesión al cerrar la tapa sin monitor externo (o si este desaparece
    /// con la tapa cerrada).
    pub lock_on_lid_close: bool,
    /// Comando de bloqueo (se ejecuta con `sh -c`).
    pub lock_command: String,
    /// Actualizarse automáticamente a las versiones nuevas.
    pub auto_update: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            lid_mode: false,
            auto_configure: true,
            lock_on_lid_close: true,
            lock_command: "loginctl lock-session".into(),
            auto_update: true,
        }
    }
}

fn path() -> PathBuf {
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
        .unwrap_or_default();
    base.join("display00").join("settings.json")
}

impl Settings {
    /// ¿Existe ya el fichero de ajustes? (si no, es la primera ejecución)
    pub fn exists() -> bool {
        path().exists()
    }

    /// El daemon siempre está activo (en reposo es casi gratis si no hay nada que hacer).
    pub fn needs_daemon(&self) -> bool {
        true
    }

    /// Lee los ajustes. Solo se vuelve a leer y parsear el fichero si ha cambiado
    /// (mtime/tamaño). Si está corrupto o a medio escribir, se conserva el último valor
    /// bueno (así un fichero roto no desactiva funciones por sorpresa).
    pub fn load() -> Self {
        let p = path();
        let stamp: Stamp = std::fs::metadata(&p)
            .ok()
            .and_then(|m| Some((m.modified().ok()?, m.len())));
        let mut cache = CACHE.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((s, v)) = cache.as_ref()
            && *s == stamp
        {
            return v.clone();
        }
        let parsed: Option<Self> = std::fs::read_to_string(&p)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok());
        let value = match (parsed, stamp) {
            (Some(v), _) => v,
            (None, Some(_)) => cache.as_ref().map(|(_, v)| v.clone()).unwrap_or_default(),
            (None, None) => Self::default(),
        };
        *cache = Some((stamp, value.clone()));
        value
    }

    pub fn save(&self) -> Result<(), String> {
        let p = path();
        std::fs::create_dir_all(p.parent().unwrap()).map_err(|e| e.to_string())?;
        let json = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        let tmp = p.with_extension("json.new");
        std::fs::write(&tmp, json).map_err(|e| e.to_string())?;
        std::fs::rename(tmp, p).map_err(|e| e.to_string())
    }
}
