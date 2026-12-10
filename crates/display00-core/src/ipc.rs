//! Comunicación con Hyprland.
//!
//! Las lecturas van directamente por el socket de control (`.socket.sock`), sin lanzar
//! procesos. Las acciones (poco frecuentes) se hacen con `hyprctl eval` porque la
//! configuración es Lua (Hyprland >= 0.55).

use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::process::Command;
use std::time::Duration;

use crate::monitor::Monitor;

/// Una instancia de Hyprland en ejecución.
#[derive(Debug, Clone)]
pub struct Hyprland {
    pub signature: String,
    dir: PathBuf,
}

fn runtime_dir() -> PathBuf {
    std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(format!("/run/user/{}", unsafe_uid())))
}

fn unsafe_uid() -> u32 {
    // Evita depender de libc: el dueño de /proc/self es el usuario actual.
    use std::os::unix::fs::MetadataExt;
    std::fs::metadata("/proc/self")
        .map(|m| m.uid())
        .unwrap_or(1000)
}

impl Hyprland {
    /// Localiza la instancia: primero `HYPRLAND_INSTANCE_SIGNATURE`, si no la más
    /// reciente de `$XDG_RUNTIME_DIR/hypr/` que acepte conexiones.
    pub fn discover() -> Result<Self, String> {
        let base = runtime_dir().join("hypr");
        if let Ok(sig) = std::env::var("HYPRLAND_INSTANCE_SIGNATURE") {
            let h = Self {
                dir: base.join(&sig),
                signature: sig,
            };
            if h.alive() {
                return Ok(h);
            }
        }
        let mut candidates: Vec<(std::time::SystemTime, Self)> = std::fs::read_dir(&base)
            .map_err(|e| format!("No se encuentra {}: {e}", base.display()))?
            .flatten()
            .filter_map(|e| {
                let mtime = e.metadata().ok()?.modified().ok()?;
                let sig = e.file_name().into_string().ok()?;
                Some((
                    mtime,
                    Self {
                        dir: e.path(),
                        signature: sig,
                    },
                ))
            })
            .collect();
        candidates.sort_by_key(|c| std::cmp::Reverse(c.0));
        candidates
            .into_iter()
            .map(|(_, h)| h)
            .find(Self::alive)
            .ok_or_else(|| "No hay ninguna instancia de Hyprland en ejecución".into())
    }

    pub fn alive(&self) -> bool {
        UnixStream::connect(self.dir.join(".socket.sock")).is_ok()
    }

    /// Petición cruda al socket de control (p. ej. `j/monitors all`).
    pub fn request(&self, cmd: &str) -> Result<String, String> {
        let mut s = UnixStream::connect(self.dir.join(".socket.sock"))
            .map_err(|e| format!("No se pudo conectar con Hyprland: {e}"))?;
        s.set_read_timeout(Some(Duration::from_secs(5))).ok();
        s.write_all(cmd.as_bytes()).map_err(|e| e.to_string())?;
        let mut out = String::new();
        s.read_to_string(&mut out).map_err(|e| e.to_string())?;
        Ok(out)
    }

    pub fn monitors(&self) -> Result<Vec<Monitor>, String> {
        let json = self.request("j/monitors all")?;
        let mut list: Vec<Monitor> =
            serde_json::from_str(&json).map_err(|e| format!("JSON de Hyprland inválido: {e}"))?;
        // `mirrorOf` es el id del origen ("none" si no duplica): traducirlo a nombre.
        let names: Vec<(i64, String)> = list.iter().map(|m| (m.id, m.name.clone())).collect();
        for m in &mut list {
            m.mirror = match m.mirror_of.as_str() {
                "" | "none" => None,
                v => v
                    .parse::<i64>()
                    .ok()
                    .and_then(|id| names.iter().find(|(i, _)| *i == id))
                    .map(|(_, n)| n.clone())
                    .or_else(|| Some(v.to_string())),
            };
        }
        Ok(list)
    }

    /// Ejecuta código Lua en Hyprland (`hyprctl eval`).
    pub fn eval(&self, lua: &str) -> Result<(), String> {
        let out = Command::new("hyprctl")
            .env("HYPRLAND_INSTANCE_SIGNATURE", &self.signature)
            .args(["eval", lua])
            .output()
            .map_err(|e| format!("No se pudo ejecutar hyprctl: {e}"))?;
        let stdout = String::from_utf8_lossy(&out.stdout);
        if !out.status.success() || stdout.trim_start().starts_with("error") {
            return Err(format!(
                "{}{}",
                stdout.trim(),
                String::from_utf8_lossy(&out.stderr).trim()
            ));
        }
        Ok(())
    }

    /// Lista de teclas/switches con bind activo (p. ej. `switch:on:Lid Switch`).
    pub fn bind_keys(&self) -> Result<Vec<String>, String> {
        let json = self.request("j/binds")?;
        let v: Vec<serde_json::Value> = serde_json::from_str(&json).map_err(|e| e.to_string())?;
        Ok(v.iter()
            .filter_map(|b| b.get("key")?.as_str().map(str::to_owned))
            .collect())
    }

    /// Abre el socket de eventos (`.socket2.sock`). Devuelve un iterador de líneas
    /// `evento>>datos` que termina cuando Hyprland se cierra.
    pub fn events(&self) -> Result<impl Iterator<Item = String> + use<>, String> {
        let s = UnixStream::connect(self.dir.join(".socket2.sock"))
            .map_err(|e| format!("No se pudo abrir el socket de eventos: {e}"))?;
        Ok(BufReader::new(s).lines().map_while(Result::ok))
    }
}
