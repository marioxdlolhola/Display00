//! Modo tapa ("clamshell"), al estilo Windows.
//!
//! El estado deseado se recalcula entero en cada `tick` a partir de dos datos — la tapa
//! y qué monitores externos hay activos — de modo que un evento perdido nunca deja el
//! sistema en un estado incorrecto:
//!
//! | Tapa    | Externo activo | Pantalla interna                       |
//! |---------|----------------|----------------------------------------|
//! | cerrada | sí             | desactivada (el externo queda único)   |
//! | cerrada | no             | activa con DPMS apagado (nunca 0 salidas) |
//! | abierta | —              | activa y encendida                      |
//!
//! Solo se reactiva la pantalla interna con la tapa abierta si la desactivamos nosotros
//! (o si la tapa acaba de abrirse), para respetar a quien la apague a propósito.
//! El DPMS solo se enciende si lo apagamos nosotros, para no pelear con hypridle.

use std::path::PathBuf;
use std::thread::sleep;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::config;
use crate::ipc::Hyprland;
use crate::lid::{self, Lid};
use crate::monitor::Monitor;
use crate::settings::Settings;

/// Configuración de la pantalla interna para poder restaurarla tal cual.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct SavedOutput {
    output: String,
    mode: String,
    position: String,
    scale: f64,
    transform: u8,
    vrr: bool,
}

impl SavedOutput {
    fn from_monitor(m: &Monitor) -> Self {
        Self {
            output: m.output_id(),
            mode: crate::modes::output_mode(m),
            position: format!("{}x{}", m.x, m.y),
            scale: m.scale,
            transform: m.transform,
            vrr: m.vrr,
        }
    }

    fn fallback(m: &Monitor) -> Self {
        Self {
            output: m.output_id(),
            mode: "preferred".into(),
            position: "auto".into(),
            scale: 1.0,
            transform: 0,
            vrr: false,
        }
    }

    fn to_lua(&self) -> String {
        format!(
            "hl.monitor({{ output = {:?}, mode = {:?}, position = {:?}, scale = {}, transform = {}, vrr = {}, disabled = false }})",
            self.output,
            self.mode,
            self.position,
            self.scale,
            self.transform,
            u8::from(self.vrr)
        )
    }
}

/// Estado persistente (sobrevive a reinicios del daemon).
#[derive(Debug, Default, Serialize, Deserialize)]
struct State {
    disabled_by_us: bool,
    dpms_off_by_us: bool,
    /// Pantallas que duplicaban la interna y dejamos de duplicar al cerrar la tapa.
    #[serde(default)]
    unmirrored: Vec<String>,
    saved: Option<SavedOutput>,
}

fn state_path() -> PathBuf {
    let base = std::env::var_os("XDG_STATE_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/state")))
        .unwrap_or_else(|| PathBuf::from("/tmp"));
    base.join("display00").join("clamshell.json")
}

pub struct Clamshell {
    hypr: Hyprland,
    state: State,
    last_lid: Option<Lid>,
}

impl Clamshell {
    pub fn new(hypr: Hyprland) -> Self {
        let state = std::fs::read_to_string(state_path())
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();
        Self {
            hypr,
            state,
            last_lid: None,
        }
    }

    /// Último estado de tapa visto (para detectar cambios con lecturas baratas).
    pub fn last_lid(&self) -> Option<Lid> {
        self.last_lid
    }

    fn save(&self) {
        let p = state_path();
        if let Some(dir) = p.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        if let Ok(json) = serde_json::to_string_pretty(&self.state) {
            let _ = std::fs::write(p, json);
        }
    }

    fn dpms(&self, m: &Monitor, on: bool) -> Result<(), String> {
        self.hypr.eval(&format!(
            "hl.dispatch(hl.dsp.dpms({{ action = {:?}, monitor = hl.get_monitor({:?}) }}))",
            if on { "enable" } else { "disable" },
            m.name
        ))
    }

    fn enable_internal(&mut self, m: &Monitor) -> Result<(), String> {
        let cfg = self
            .state
            .saved
            .clone()
            .unwrap_or_else(|| SavedOutput::fallback(m));
        log(&format!(
            "activando {} ({} en {})",
            m.name, cfg.mode, cfg.position
        ));
        self.hypr.eval(&cfg.to_lua())?;
        self.state.disabled_by_us = false;
        // Hyprland necesita un instante para recrear la salida antes de aceptar DPMS.
        sleep(Duration::from_millis(500));
        Ok(())
    }

    fn disable_internal(&mut self, m: &Monitor, monitors: &[Monitor]) -> Result<(), String> {
        // Las pantallas que duplican la interna se quedarían sin imagen: pasan a ser
        // pantallas normales en su lugar, y se recuerdan para volver a duplicar al abrir.
        for ext in monitors
            .iter()
            .filter(|e| !e.disabled && e.mirror.as_deref() == Some(m.name.as_str()))
        {
            log(&format!(
                "{} deja de duplicar {} mientras la tapa esté cerrada",
                ext.name, m.name
            ));
            let mut e = ext.clone();
            e.mirror = None;
            (e.x, e.y) = (m.x, m.y);
            config::apply_partial(&self.hypr, &[e])?;
            self.note_unmirrored(&ext.name);
        }
        log(&format!(
            "desactivando {} (tapa cerrada con monitor externo)",
            m.name
        ));
        self.hypr.eval(&format!(
            "hl.monitor({{ output = {:?}, disabled = true }})",
            m.output_id()
        ))?;
        self.state.disabled_by_us = true;
        self.state.dpms_off_by_us = false;
        Ok(())
    }

    /// Anota una pantalla que duplicaba la interna, para volver a duplicarla al abrir.
    pub fn note_unmirrored(&mut self, name: &str) {
        if !self.state.unmirrored.iter().any(|n| n == name) {
            self.state.unmirrored.push(name.to_string());
            self.save();
        }
    }

    /// Tapa abierta y pantalla interna activa: restaurar los espejos pendientes.
    fn remirror(&mut self) -> Result<(), String> {
        if self.state.unmirrored.is_empty() {
            return Ok(());
        }
        let monitors = self.hypr.monitors()?;
        let Some(internal) = monitors.iter().find(|m| m.is_internal() && !m.disabled) else {
            return Ok(());
        };
        for name in std::mem::take(&mut self.state.unmirrored) {
            if let Some(ext) = monitors.iter().find(|m| m.name == name && !m.disabled) {
                log(&format!("{} vuelve a duplicar {}", ext.name, internal.name));
                let mut e = ext.clone();
                e.mirror = Some(internal.name.clone());
                config::apply_partial(&self.hypr, &[e])?;
            }
        }
        self.save();
        Ok(())
    }

    /// Se ha desactivado el modo tapa: deshacer lo que hubiéramos hecho.
    pub fn release(&mut self) -> Result<(), String> {
        self.last_lid = lid::state();
        if !self.state.disabled_by_us && !self.state.dpms_off_by_us {
            return self.remirror();
        }
        let monitors = self.hypr.monitors()?;
        let Some(internal) = monitors.iter().find(|m| m.is_internal()).cloned() else {
            return Ok(());
        };
        log("modo tapa desactivado: restaurando la pantalla interna");
        if internal.disabled && self.state.disabled_by_us {
            self.enable_internal(&internal)?;
        }
        self.dpms(&internal, true)?;
        self.state.dpms_off_by_us = false;
        self.state.disabled_by_us = false;
        self.save();
        self.remirror()
    }

    /// Recalcula y aplica el estado deseado.
    pub fn tick(&mut self) -> Result<(), String> {
        let Some(lid) = lid::state() else {
            return Ok(()); // sin tapa: nada que hacer
        };
        let lid_changed = self.last_lid.is_some_and(|l| l != lid);
        self.last_lid = Some(lid);
        if lid_changed {
            log(&format!(
                "tapa {}",
                if lid == Lid::Closed {
                    "cerrada"
                } else {
                    "abierta"
                }
            ));
        }

        let monitors = self.hypr.monitors()?;
        let Some(internal) = monitors.iter().find(|m| m.is_internal()).cloned() else {
            return Ok(());
        };
        let external_active = monitors
            .iter()
            .any(|m| !m.is_internal() && !m.is_virtual() && !m.disabled);

        // Recordar la configuración de la interna mientras está activa.
        if !internal.disabled {
            let current = SavedOutput::from_monitor(&internal);
            if self.state.saved.as_ref() != Some(&current) {
                self.state.saved = Some(current);
                self.save();
            }
        }

        let actions = decide(&Input {
            lid,
            lid_changed,
            external_active,
            internal_disabled: internal.disabled,
            internal_dpms_on: internal.dpms_status,
            disabled_by_us: self.state.disabled_by_us,
            dpms_off_by_us: self.state.dpms_off_by_us,
        });
        let mut result = Ok(());
        for action in actions {
            let r = match action {
                Action::Lock => {
                    lock_session();
                    Ok(())
                }
                Action::Disable => self.disable_internal(&internal, &monitors),
                Action::Enable => {
                    if lid == Lid::Closed {
                        log("no queda ningún monitor externo: restaurando la pantalla interna");
                    }
                    self.enable_internal(&internal)
                }
                Action::DpmsOff => self.dpms(&internal, false).map(|_| {
                    self.state.dpms_off_by_us = true;
                }),
                Action::DpmsOn => self.dpms(&internal, true).map(|_| {
                    self.state.dpms_off_by_us = false;
                }),
            };
            if r.is_err() {
                result = r;
                break;
            }
        }
        if result.is_ok() && lid == Lid::Open {
            result = self.remirror();
        }
        self.save();
        result
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Lock,
    Disable,
    Enable,
    DpmsOff,
    DpmsOn,
}

#[derive(Debug, Clone, Copy)]
pub struct Input {
    pub lid: Lid,
    pub lid_changed: bool,
    pub external_active: bool,
    pub internal_disabled: bool,
    pub internal_dpms_on: bool,
    pub disabled_by_us: bool,
    pub dpms_off_by_us: bool,
}

/// Decisión pura (sin efectos): qué hacer con la pantalla interna.
pub fn decide(i: &Input) -> Vec<Action> {
    use Action::*;
    match i.lid {
        Lid::Closed if i.external_active => {
            if i.internal_disabled {
                vec![]
            } else {
                vec![Disable]
            }
        }
        // Sin externo: la interna debe existir (nunca dejar Hyprland sin salidas),
        // pero apagada porque la tapa está cerrada.
        // Se bloquea al cerrar la tapa o si el externo desaparece con la tapa cerrada.
        Lid::Closed => {
            let mut a = Vec::new();
            if i.lid_changed || i.internal_disabled {
                a.push(Lock);
            }
            if i.internal_disabled {
                a.extend([Enable, DpmsOff]);
            } else if i.internal_dpms_on {
                a.push(DpmsOff);
            }
            a
        }
        Lid::Open => {
            if i.internal_disabled && (i.disabled_by_us || i.lid_changed) {
                vec![Enable, DpmsOn]
            } else if !i.internal_disabled
                && !i.internal_dpms_on
                && (i.dpms_off_by_us || i.lid_changed)
            {
                vec![DpmsOn]
            } else {
                vec![]
            }
        }
    }
}

/// Bloquea la sesión según los ajustes. `setsid -f` desacopla el bloqueador para que
/// el daemon no espere por él ni lo arrastre si se reinicia.
fn lock_session() {
    let settings = Settings::load();
    if !settings.lock_on_lid_close || settings.lock_command.trim().is_empty() {
        return;
    }
    log(&format!("bloqueando sesión: {}", settings.lock_command));
    let spawned = std::process::Command::new("setsid")
        .args(["-f", "sh", "-c", &settings.lock_command])
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status();
    if let Err(e) = spawned {
        log(&format!("error al bloquear: {e}"));
    }
}

fn load_state() -> Option<State> {
    serde_json::from_str(&std::fs::read_to_string(state_path()).ok()?).ok()
}

fn held_saved(m: &Monitor) -> Option<SavedOutput> {
    if !(m.is_internal() && m.disabled) {
        return None;
    }
    let state = load_state()?;
    let saved = state.saved?;
    (state.disabled_by_us && saved.output == m.output_id()).then_some(saved)
}

/// ¿Está esta salida desactivada por el modo tapa (y no por decisión del usuario)?
pub fn is_held(m: &Monitor) -> bool {
    held_saved(m).is_some()
}

/// El monitor "como debería estar": si el modo tapa lo tiene desactivado, devuelve su
/// configuración real (la de antes de cerrar la tapa) y activo. Si no, tal cual.
pub fn effective(m: &Monitor) -> Monitor {
    let Some(saved) = held_saved(m) else {
        return m.clone();
    };
    let mut e = m.clone();
    e.disabled = false;
    e.scale = saved.scale;
    e.transform = saved.transform;
    e.vrr = saved.vrr;
    if let Some((x, y)) = saved.position.split_once('x') {
        if let (Ok(x), Ok(y)) = (x.parse(), y.parse()) {
            (e.x, e.y) = (x, y);
        }
    }
    if let Some((res, hz)) = saved.mode.split_once('@') {
        if let Some((w, h)) = res.split_once('x') {
            if let (Ok(w), Ok(h), Ok(hz)) = (w.parse(), h.parse(), hz.parse()) {
                (e.width, e.height, e.refresh_rate) = (w, h, hz);
            }
        }
    }
    e
}

pub fn log(msg: &str) {
    eprintln!("[Display00] {msg}");
}

#[cfg(test)]
mod tests {
    use super::*;
    use Action::*;

    fn base() -> Input {
        Input {
            lid: Lid::Open,
            lid_changed: false,
            external_active: false,
            internal_disabled: false,
            internal_dpms_on: true,
            disabled_by_us: false,
            dpms_off_by_us: false,
        }
    }

    #[test]
    fn abierta_y_normal_no_hace_nada() {
        assert_eq!(decide(&base()), vec![]);
    }

    #[test]
    fn cerrar_con_externo_desactiva_interna() {
        let i = Input {
            lid: Lid::Closed,
            lid_changed: true,
            external_active: true,
            ..base()
        };
        assert_eq!(decide(&i), vec![Disable]);
    }

    #[test]
    fn cerrada_con_externo_e_interna_ya_desactivada_es_estable() {
        let i = Input {
            lid: Lid::Closed,
            external_active: true,
            internal_disabled: true,
            disabled_by_us: true,
            ..base()
        };
        assert_eq!(decide(&i), vec![]);
    }

    #[test]
    fn cerrada_y_se_apaga_el_externo_restaura_interna_apagada() {
        // El caso crítico: nunca dejar Hyprland sin salidas.
        let i = Input {
            lid: Lid::Closed,
            external_active: false,
            internal_disabled: true,
            disabled_by_us: true,
            ..base()
        };
        assert_eq!(decide(&i), vec![Lock, Enable, DpmsOff]);
    }

    #[test]
    fn cerrada_sin_externo_y_vuelve_el_externo() {
        let i = Input {
            lid: Lid::Closed,
            external_active: true,
            internal_dpms_on: false,
            dpms_off_by_us: true,
            ..base()
        };
        assert_eq!(decide(&i), vec![Disable]);
    }

    #[test]
    fn cerrar_sin_externo_bloquea_y_apaga_el_panel() {
        let i = Input {
            lid: Lid::Closed,
            lid_changed: true,
            ..base()
        };
        assert_eq!(decide(&i), vec![Lock, DpmsOff]);
    }

    #[test]
    fn cerrada_sin_externo_ya_apagada_es_estable() {
        let i = Input {
            lid: Lid::Closed,
            internal_dpms_on: false,
            dpms_off_by_us: true,
            ..base()
        };
        assert_eq!(decide(&i), vec![]);
    }

    #[test]
    fn abrir_tras_modo_externo_restaura_interna() {
        let i = Input {
            lid: Lid::Open,
            lid_changed: true,
            external_active: true,
            internal_disabled: true,
            disabled_by_us: true,
            ..base()
        };
        assert_eq!(decide(&i), vec![Enable, DpmsOn]);
    }

    #[test]
    fn abrir_tras_cerrar_sin_externo_enciende_panel() {
        let i = Input {
            lid: Lid::Open,
            lid_changed: true,
            internal_dpms_on: false,
            dpms_off_by_us: true,
            ..base()
        };
        assert_eq!(decide(&i), vec![DpmsOn]);
    }

    #[test]
    fn respeta_interna_desactivada_a_mano_con_tapa_abierta() {
        let i = Input {
            internal_disabled: true,
            disabled_by_us: false,
            external_active: true,
            ..base()
        };
        assert_eq!(decide(&i), vec![]);
    }

    #[test]
    fn cerrar_con_externo_no_bloquea() {
        let i = Input {
            lid: Lid::Closed,
            lid_changed: true,
            external_active: true,
            ..base()
        };
        assert!(!decide(&i).contains(&Lock));
    }

    #[test]
    fn panel_reencendido_con_tapa_cerrada_se_apaga_sin_rebloquear() {
        let i = Input {
            lid: Lid::Closed,
            internal_dpms_on: true,
            ..base()
        };
        assert_eq!(decide(&i), vec![DpmsOff]);
    }

    #[test]
    fn no_pelea_con_hypridle() {
        // Panel apagado por inactividad (no por nosotros) con la tapa abierta: no tocar.
        let i = Input {
            internal_dpms_on: false,
            dpms_off_by_us: false,
            ..base()
        };
        assert_eq!(decide(&i), vec![]);
    }
}
