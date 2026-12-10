//! Instalación y control del servicio de usuario `display00d` (systemd --user).

use std::path::{Path, PathBuf};
use std::process::Command;

pub const UNIT: &str = "display00d.service";

fn home() -> PathBuf {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_default()
}

/// Copia instalada del daemon (independiente de la carpeta de compilación).
pub fn installed_binary() -> PathBuf {
    home().join(".local/share/display00/display00d")
}

fn unit_path() -> PathBuf {
    home().join(".config/systemd/user").join(UNIT)
}

fn systemctl(args: &[&str]) -> Result<String, String> {
    let out = Command::new("systemctl")
        .arg("--user")
        .args(args)
        .output()
        .map_err(|e| format!("No se pudo ejecutar systemctl: {e}"))?;
    let stdout = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if out.status.success() {
        Ok(stdout)
    } else {
        Err(format!(
            "{stdout}{}",
            String::from_utf8_lossy(&out.stderr).trim()
        ))
    }
}

pub fn is_active() -> bool {
    systemctl(&["is-active", UNIT]).is_ok()
}

pub fn is_enabled() -> bool {
    systemctl(&["is-enabled", UNIT]).is_ok()
}

fn unit_contents(bin: &Path) -> String {
    format!(
        "[Unit]
Description=Display00: autoconfiguración de monitores y modo tapa (Hyprland)
After=graphical-session.target

[Service]
Type=simple
ExecStart={}
KillMode=process
Restart=always
RestartSec=2

[Install]
WantedBy=default.target
",
        bin.display()
    )
}

/// Instala (o actualiza) el daemon y lo arranca. Si ya está instalado, idéntico y en
/// marcha no se reinicia (los ajustes se leen en vivo): así activar o desactivar una
/// opción no corta el daemon ni suelta el bloqueo de la tapa.
pub fn enable(source_binary: &Path) -> Result<(), String> {
    let bin = installed_binary();
    std::fs::create_dir_all(bin.parent().unwrap()).map_err(|e| e.to_string())?;
    let new_bytes = std::fs::read(source_binary)
        .map_err(|e| format!("No se pudo leer {}: {e}", source_binary.display()))?;
    let same_bin = std::fs::read(&bin).is_ok_and(|old| old == new_bytes);
    if !same_bin {
        // Copia + rename: permite actualizar aunque el binario antiguo esté en ejecución.
        let tmp = bin.with_extension("new");
        std::fs::write(&tmp, &new_bytes)
            .map_err(|e| format!("No se pudo copiar {}: {e}", source_binary.display()))?;
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o755))
                .map_err(|e| e.to_string())?;
        }
        std::fs::rename(&tmp, &bin).map_err(|e| e.to_string())?;
    }

    let unit = unit_path();
    let unit_text = unit_contents(&bin);
    let same_unit = std::fs::read_to_string(&unit).is_ok_and(|t| t == unit_text);
    if same_bin && same_unit && is_enabled() && is_active() {
        return Ok(());
    }
    std::fs::create_dir_all(unit.parent().unwrap()).map_err(|e| e.to_string())?;
    std::fs::write(&unit, unit_text).map_err(|e| e.to_string())?;

    systemctl(&["daemon-reload"])?;
    systemctl(&["enable", UNIT])?;
    systemctl(&["restart", UNIT])?;
    Ok(())
}

/// Para y desactiva el daemon. Antes de parar, el daemon no restaura nada: si la tapa
/// está cerrada con el externo activo, el usuario sigue con el externo como único.
pub fn disable() -> Result<(), String> {
    if unit_path().exists() {
        systemctl(&["disable", "--now", UNIT])?;
    }
    Ok(())
}

/// Arranca o para el daemon según los ajustes (lo necesita cualquier función activa).
pub fn sync(settings: &crate::settings::Settings, source_binary: &Path) -> Result<(), String> {
    if settings.needs_daemon() {
        enable(source_binary)
    } else {
        disable()
    }
}
