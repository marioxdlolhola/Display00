//! Memoria de monitores y perfiles (`~/.config/display00/monitors.json`).
//!
//! - **Por monitor** (identificado por su EDID: fabricante + modelo + nº de serie) se
//!   recuerdan resolución, refresco, escala, rotación y VRR.
//! - **Por combinación de monitores conectados** se recuerda la disposición completa
//!   (posiciones y cuáles están activos), porque una posición solo tiene sentido respecto
//!   a los demás monitores.
//!
//! Al cambiar el conjunto de monitores conectados:
//! 1. Si esa combinación ya tiene perfil, se restaura tal cual.
//! 2. Si no, cada monitor conocido recupera su configuración, cada monitor nuevo recibe
//!    la máxima resolución con la máxima tasa de refresco, y los que no estaban antes se
//!    colocan a la derecha. El resultado se guarda como perfil de esa combinación.

use std::collections::BTreeMap;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::clamshell;
use crate::config;
use crate::monitor::Monitor;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MonitorConf {
    pub width: u32,
    pub height: u32,
    pub refresh: f64,
    pub scale: f64,
    pub transform: u8,
    pub vrr: bool,
}

impl MonitorConf {
    pub fn of(m: &Monitor) -> Self {
        Self {
            width: m.width,
            height: m.height,
            refresh: m.refresh_rate,
            scale: m.scale,
            transform: m.transform,
            vrr: m.vrr,
        }
    }

    fn apply_to(&self, m: &mut Monitor) {
        m.width = self.width;
        m.height = self.height;
        m.refresh_rate = self.refresh;
        m.scale = self.scale;
        m.transform = self.transform;
        m.vrr = self.vrr;
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Placement {
    pub x: i32,
    pub y: i32,
    pub enabled: bool,
    /// Pantalla que duplica (identificador EDID del origen), si es un espejo.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mirror: Option<String>,
    #[serde(flatten)]
    pub conf: MonitorConf,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Position {
    pub x: i32,
    pub y: i32,
}

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Db {
    /// Configuración por monitor (clave: identificador EDID).
    pub monitors: BTreeMap<String, MonitorConf>,
    /// Última posición de cada monitor, para combinaciones que aún no tienen disposición.
    pub positions: BTreeMap<String, Position>,
    /// Disposición por combinación (clave: identificadores ordenados, unidos por " + ").
    pub profiles: BTreeMap<String, BTreeMap<String, Placement>>,
}

fn path() -> PathBuf {
    std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
        .unwrap_or_default()
        .join("display00")
        .join("monitors.json")
}

impl Db {
    /// `None` si todavía no existe (primera ejecución).
    pub fn load() -> Option<Self> {
        let p = path();
        let text = std::fs::read_to_string(&p).ok()?;
        let Ok(mut db) = serde_json::from_str::<Self>(&text) else {
            // Corrupto: se aparta (no se pierde) y se trata como primera ejecución.
            let _ = std::fs::rename(&p, p.with_extension("json.corrupt"));
            return None;
        };
        // Ficheros anteriores sin posiciones por monitor: tomarlas de las disposiciones.
        for profile in db.profiles.values() {
            for (id, p) in profile.iter().filter(|(_, p)| p.enabled) {
                db.positions
                    .entry(id.clone())
                    .or_insert(Position { x: p.x, y: p.y });
            }
        }
        Some(db)
    }

    pub fn save(&self) -> Result<(), String> {
        let p = path();
        std::fs::create_dir_all(p.parent().unwrap()).map_err(|e| e.to_string())?;
        let json = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        let tmp = p.with_extension("json.new");
        std::fs::write(&tmp, json).map_err(|e| e.to_string())?;
        std::fs::rename(tmp, p).map_err(|e| e.to_string())
    }

    /// Primera ejecución: se importa lo que ya hay (monitores conectados tal como están y
    /// reglas de `monitors.lua`) para no cambiar nada de golpe.
    pub fn seed(monitors: &[Monitor]) -> Self {
        let mut db = Db::default();
        if let Ok(src) = std::fs::read_to_string(config::target_file()) {
            for (output, conf, pos) in config::parse_lua_rules(&src) {
                let id = output.strip_prefix("desc:").unwrap_or(&output).to_string();
                if let Some((x, y)) = pos {
                    db.positions.insert(id.clone(), Position { x, y });
                }
                db.monitors.insert(id, conf);
            }
        }
        db.remember(monitors);
        db
    }

    /// Guarda la disposición actual: configuración de cada monitor y perfil de la
    /// combinación. Se usa al confirmar cambios en la app.
    pub fn remember(&mut self, monitors: &[Monitor]) {
        let physical = physical(monitors);
        let mut profile = BTreeMap::new();
        for (id, m) in &physical {
            // Un monitor recién conectado puede listarse sin modo (0x0): no memorizarlo.
            if !m.disabled && m.width > 0 && m.height > 0 {
                self.monitors.insert(id.clone(), MonitorConf::of(m));
                self.positions
                    .insert(id.clone(), Position { x: m.x, y: m.y });
            }
            let conf = self
                .monitors
                .get(id)
                .cloned()
                .unwrap_or_else(|| MonitorConf::of(m));
            profile.insert(
                id.clone(),
                Placement {
                    x: m.x,
                    y: m.y,
                    enabled: !m.disabled,
                    // Se guarda el origen por EDID: el conector puede cambiar.
                    mirror: m.mirror.as_ref().and_then(|src| {
                        physical
                            .iter()
                            .find(|(_, o)| &o.name == src)
                            .map(|(id, _)| id.clone())
                    }),
                    conf,
                },
            );
        }
        self.profiles.insert(key(&physical), profile);
    }
}

impl Db {
    /// Olvida un monitor y todos los perfiles en los que aparece.
    pub fn forget(&mut self, id: &str) {
        self.monitors.remove(id);
        self.positions.remove(id);
        self.profiles.retain(|_, p| !p.contains_key(id));
    }
}

/// Monitores físicos con su identificador único y su estado "efectivo" (si el modo tapa
/// tiene la interna desactivada, se usa su configuración real).
pub fn physical(monitors: &[Monitor]) -> Vec<(String, Monitor)> {
    let list: Vec<&Monitor> = monitors.iter().filter(|m| !m.is_virtual()).collect();
    list.iter()
        .map(|m| {
            let base = if m.description.is_empty() {
                m.name.clone()
            } else {
                m.description.clone()
            };
            // Dos monitores idénticos sin nº de serie: se distinguen por el puerto.
            let dup = !m.description.is_empty()
                && list
                    .iter()
                    .filter(|o| o.description == m.description)
                    .count()
                    > 1;
            let id = if dup {
                format!("{base} @{}", m.name)
            } else {
                base
            };
            (id, clamshell::effective(m))
        })
        .collect()
}

pub fn key(physical: &[(String, Monitor)]) -> String {
    let mut ids: Vec<&str> = physical.iter().map(|(id, _)| id.as_str()).collect();
    ids.sort_unstable();
    ids.join(" + ")
}

/// Máxima resolución y, dentro de ella, la máxima tasa de refresco.
pub fn best_mode(m: &Monitor) -> Option<(u32, u32, f64)> {
    m.available_modes
        .iter()
        .filter_map(|s| {
            let (res, hz) = s.trim_end_matches("Hz").split_once('@')?;
            let (w, h) = res.split_once('x')?;
            Some((
                w.parse::<u32>().ok()?,
                h.parse::<u32>().ok()?,
                hz.parse::<f64>().ok()?,
            ))
        })
        .max_by(|a, b| {
            (a.0 as u64 * a.1 as u64)
                .cmp(&(b.0 as u64 * b.1 as u64))
                .then(a.2.total_cmp(&b.2))
        })
}

/// Tamaño en coordenadas de layout (con escala y rotación).
fn logical_size(m: &Monitor) -> (i32, i32) {
    let (w, h) = if m.transform % 2 == 1 {
        (m.height, m.width)
    } else {
        (m.width, m.height)
    };
    let s = if m.scale > 0.0 { m.scale } else { 1.0 };
    ((w as f64 / s).round() as i32, (h as f64 / s).round() as i32)
}

fn overlaps(a: &Monitor, b: &Monitor) -> bool {
    let (aw, ah) = logical_size(a);
    let (bw, bh) = logical_size(b);
    a.x < b.x + bw && b.x < a.x + aw && a.y < b.y + bh && b.y < a.y + ah
}

/// Resultado de planificar una combinación de monitores.
pub struct Plan {
    /// Estado deseado de cada monitor físico.
    pub desired: Vec<Monitor>,
    /// Monitores que se han configurado por primera vez.
    pub new_monitors: Vec<String>,
    /// Si se ha restaurado un perfil existente.
    pub from_profile: bool,
}

/// Calcula el estado deseado para los monitores conectados y actualiza la base de datos.
/// `previous` son los identificadores conectados antes del cambio (cuyas posiciones se
/// respetan al componer una combinación nueva).
pub fn plan(db: &mut Db, monitors: &[Monitor], previous: Option<&[String]>) -> Plan {
    let physical = physical(monitors);
    let k = key(&physical);

    if let Some(profile) = db.profiles.get(&k) {
        let desired = physical
            .iter()
            .map(|(id, m)| {
                let mut d = m.clone();
                if let Some(p) = profile.get(id) {
                    if p.conf.width > 0 && p.conf.height > 0 {
                        p.conf.apply_to(&mut d);
                    }
                    (d.x, d.y, d.disabled) = (p.x, p.y, !p.enabled);
                    d.mirror = p.mirror.as_ref().and_then(|src| {
                        physical
                            .iter()
                            .find(|(i, _)| i == src)
                            .map(|(_, o)| o.name.clone())
                    });
                }
                d
            })
            .collect();
        return Plan {
            desired,
            new_monitors: vec![],
            from_profile: true,
        };
    }

    // Combinación nueva: componer.
    let mut desired: Vec<(String, Monitor, bool)> = Vec::new(); // (id, monitor, colocar)
    let mut new_monitors = Vec::new();
    for (id, m) in &physical {
        let mut d = m.clone();
        if let Some(conf) = db.monitors.get(id).filter(|c| c.width > 0 && c.height > 0) {
            conf.apply_to(&mut d);
        } else {
            if let Some((w, h, hz)) = best_mode(m) {
                (d.width, d.height, d.refresh_rate) = (w, h, hz);
            }
            new_monitors.push(id.clone());
        }
        let keep_position = previous.is_none_or(|p| p.contains(id));
        desired.push((id.clone(), d, !keep_position));
    }

    // Los que no estaban antes vuelven a su última posición si no se solapa con nadie...
    for i in 0..desired.len() {
        let Some(pos) = db
            .positions
            .get(&desired[i].0)
            .copied()
            .filter(|_| desired[i].2)
        else {
            continue;
        };
        let mut candidate = desired[i].1.clone();
        (candidate.x, candidate.y) = (pos.x, pos.y);
        let free = desired
            .iter()
            .enumerate()
            .filter(|(j, (_, m, place))| *j != i && !*place && !m.disabled)
            .all(|(_, (_, m, _))| !overlaps(&candidate, m));
        if free {
            let d = &mut desired[i];
            (d.1.x, d.1.y, d.1.disabled, d.2) = (pos.x, pos.y, false, false);
        }
    }

    // ...y si no, a la derecha de los demás (en orden de conexión).
    for i in 0..desired.len() {
        if !desired[i].2 {
            continue;
        }
        let anchor = desired
            .iter()
            .enumerate()
            .filter(|(j, (_, m, place))| *j != i && !*place && !m.disabled)
            .map(|(_, (_, m, _))| (m.x + logical_size(m).0, m.y))
            .max_by_key(|(right, _)| *right);
        let (x, y) = anchor.unwrap_or((0, 0));
        let d = &mut desired[i];
        (d.1.x, d.1.y, d.1.disabled, d.2) = (x, y, false, false);
    }

    let desired: Vec<Monitor> = desired.into_iter().map(|(_, m, _)| m).collect();
    db.remember(&desired);
    Plan {
        desired,
        new_monitors,
        from_profile: false,
    }
}

/// ¿Coincide el estado actual con el deseado? (para no reconfigurar sin necesidad)
pub fn same(a: &Monitor, b: &Monitor) -> bool {
    a.disabled == b.disabled
        && (a.disabled
            || (a.width == b.width
                && a.height == b.height
                && (a.refresh_rate - b.refresh_rate).abs() < 0.5
                && a.x == b.x
                && a.y == b.y
                && (a.scale - b.scale).abs() < 0.01
                && a.transform == b.transform
                && a.vrr == b.vrr
                && a.mirror == b.mirror))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mon(name: &str, desc: &str, w: u32, h: u32, hz: f64, x: i32, modes: &[&str]) -> Monitor {
        serde_json::from_value(serde_json::json!({
            "id": 0, "name": name, "description": desc, "width": w, "height": h,
            "refreshRate": hz, "x": x, "y": 0, "scale": 1.0,
            "availableModes": modes,
        }))
        .unwrap()
    }

    fn laptop(x: i32) -> Monitor {
        mon(
            "eDP-1",
            "Lenovo",
            1920,
            1080,
            60.0,
            x,
            &["1920x1080@60.00Hz"],
        )
    }

    const FAST: &[&str] = &[
        "1920x1080@60.00Hz",
        "2560x1440@59.95Hz",
        "2560x1440@540.00Hz",
        "2560x1440@144.00Hz",
        "1920x1080@600.00Hz",
    ];

    #[test]
    fn mejor_modo_prioriza_resolucion_y_luego_refresco() {
        let m = mon("DP-1", "X", 1920, 1080, 60.0, 0, FAST);
        assert_eq!(best_mode(&m), Some((2560, 1440, 540.0)));
    }

    #[test]
    fn monitor_nuevo_al_maximo_y_a_la_derecha() {
        let mut db = Db::default();
        db.remember(&[laptop(0)]);
        let ext = mon("DP-1", "Nuevo", 1920, 1080, 60.0, 0, FAST);
        let plan = plan(&mut db, &[laptop(0), ext], Some(&["Lenovo".into()]));
        let d = &plan.desired[1];
        assert_eq!((d.width, d.height, d.refresh_rate), (2560, 1440, 540.0));
        assert_eq!((d.x, d.y), (1920, 0));
        assert_eq!(plan.new_monitors, vec!["Nuevo".to_string()]);
        assert!(db.monitors.contains_key("Nuevo"));
        assert!(db.profiles.contains_key("Lenovo + Nuevo"));
    }

    #[test]
    fn monitor_conocido_recupera_su_configuracion_en_otra_combinacion() {
        let mut db = Db::default();
        db.remember(&[laptop(0)]);
        // El usuario eligió 144 Hz para este monitor en otra mesa.
        db.monitors.insert(
            "Conocido".into(),
            MonitorConf {
                width: 2560,
                height: 1440,
                refresh: 144.0,
                scale: 1.25,
                transform: 0,
                vrr: true,
            },
        );
        let ext = mon("HDMI-A-1", "Conocido", 1920, 1080, 60.0, 0, FAST);
        let plan = plan(&mut db, &[laptop(0), ext], Some(&["Lenovo".into()]));
        let d = &plan.desired[1];
        assert_eq!(
            (d.width, d.height, d.refresh_rate, d.scale, d.vrr),
            (2560, 1440, 144.0, 1.25, true)
        );
        assert!(plan.new_monitors.is_empty());
    }

    #[test]
    fn combinacion_conocida_restaura_el_perfil_exacto() {
        let mut db = Db::default();
        // Perfil guardado: externo a la IZQUIERDA del portátil.
        let ext = mon("DP-1", "Ext", 2560, 1440, 144.0, 0, FAST);
        db.remember(&[laptop(2560), ext.clone()]);
        // Al reconectar, Hyprland lo pone en otra posición: el perfil lo corrige.
        let mut ext_moved = ext;
        ext_moved.x = 1920;
        let plan = plan(&mut db, &[laptop(0), ext_moved], Some(&["Lenovo".into()]));
        assert!(plan.from_profile);
        assert_eq!(plan.desired[0].x, 2560);
        assert_eq!(plan.desired[1].x, 0);
    }

    #[test]
    fn monitor_vuelve_a_su_ultima_posicion_en_combinacion_nueva() {
        let mut db = Db::default();
        db.remember(&[laptop(0)]);
        // Este monitor estuvo a la izquierda (x = -2560) en otra mesa.
        db.positions
            .insert("Ext".into(), Position { x: -2560, y: 100 });
        let ext = mon("DP-1", "Ext", 2560, 1440, 144.0, 1920, FAST);
        let plan = plan(&mut db, &[laptop(0), ext], Some(&["Lenovo".into()]));
        assert_eq!((plan.desired[1].x, plan.desired[1].y), (-2560, 100));
    }

    #[test]
    fn ultima_posicion_solapada_se_coloca_a_la_derecha() {
        let mut db = Db::default();
        db.remember(&[laptop(0)]);
        db.positions.insert("Ext".into(), Position { x: 500, y: 0 }); // encima del portátil
        let ext = mon("DP-1", "Ext", 2560, 1440, 144.0, 0, FAST);
        let plan = plan(&mut db, &[laptop(0), ext], Some(&["Lenovo".into()]));
        assert_eq!((plan.desired[1].x, plan.desired[1].y), (1920, 0));
    }

    #[test]
    fn al_confirmar_se_guarda_la_posicion_por_monitor() {
        let mut db = Db::default();
        let ext = mon("DP-1", "Ext", 2560, 1440, 144.0, 4513, FAST);
        db.remember(&[laptop(0), ext]);
        assert_eq!(db.positions["Ext"], Position { x: 4513, y: 0 });
    }

    #[test]
    fn el_espejo_se_guarda_por_edid_y_se_restaura_con_el_conector_actual() {
        let mut db = Db::default();
        let mut ext = mon("HDMI-A-1", "Ext", 1920, 1080, 60.0, 0, FAST);
        ext.mirror = Some("eDP-1".into());
        db.remember(&[laptop(0), ext.clone()]);
        assert_eq!(
            db.profiles["Ext + Lenovo"]["Ext"].mirror.as_deref(),
            Some("Lenovo")
        );
        // Mismo monitor, ahora en otro puerto y sin espejo: el perfil lo restaura.
        let mut moved = ext;
        (moved.name, moved.mirror) = ("DP-1".into(), None);
        let plan = plan(&mut db, &[laptop(0), moved], None);
        assert_eq!(plan.desired[1].mirror.as_deref(), Some("eDP-1"));
    }

    #[test]
    fn identicos_sin_serie_se_distinguen_por_puerto() {
        let a = mon("DP-1", "Same", 1920, 1080, 60.0, 0, &[]);
        let b = mon("DP-2", "Same", 1920, 1080, 60.0, 1920, &[]);
        let ids: Vec<String> = physical(&[a, b]).into_iter().map(|(id, _)| id).collect();
        assert_eq!(ids, vec!["Same @DP-1", "Same @DP-2"]);
    }

    #[test]
    fn ignora_salidas_virtuales() {
        let h = mon("HEADLESS-1", "", 1920, 1080, 60.0, 0, &[]);
        assert!(physical(&[laptop(0), h]).len() == 1);
    }
}

/// Aplicador para el daemon: actúa solo cuando cambia el conjunto de monitores
/// conectados, así nunca pisa lo que el usuario esté probando desde la app.
#[derive(Default)]
pub struct AutoConfig {
    last: Option<Vec<String>>,
    unmirrored: Vec<String>,
}

impl AutoConfig {
    /// Espejos de la pantalla interna que no se han podido aplicar con la tapa cerrada
    /// (el modo tapa los volverá a duplicar al abrirla).
    pub fn take_unmirrored(&mut self) -> Vec<String> {
        std::mem::take(&mut self.unmirrored)
    }

    /// `skip_internal`: no tocar la pantalla interna (la gestiona el modo tapa).
    pub fn tick(
        &mut self,
        hypr: &crate::ipc::Hyprland,
        skip_internal: bool,
    ) -> Result<bool, String> {
        let monitors = hypr.monitors()?;
        let phys = physical(&monitors);
        let mut ids: Vec<String> = phys.iter().map(|(id, _)| id.clone()).collect();
        ids.sort_unstable();
        if self.last.as_ref() == Some(&ids) {
            return Ok(false);
        }
        if ids.is_empty() {
            // Sin monitores físicos (p. ej. durante un hotplug): no hay nada que planificar
            // ni perfil que guardar, pero al volver hay que tratarlo como un cambio.
            self.last = Some(ids);
            return Ok(false);
        }
        let previous = self.last.replace(ids.clone());

        let Some(mut db) = Db::load() else {
            clamshell::log("primera ejecución: importando la configuración actual de monitores");
            Db::seed(&monitors).save()?;
            return Ok(false);
        };

        let plan = plan(&mut db, &monitors, previous.as_deref());
        for id in &plan.new_monitors {
            clamshell::log(&format!("monitor nuevo: {id}"));
        }
        // Con la tapa cerrada (modo tapa), un espejo de la pantalla interna no puede
        // aplicarse: se deja como pantalla normal en su lugar y el modo tapa lo volverá a
        // duplicar al abrir la tapa.
        let internal = monitors
            .iter()
            .find(|m| m.is_internal())
            .map(clamshell::effective);
        let desired: Vec<Monitor> = plan
            .desired
            .iter()
            .cloned()
            .map(|mut d| {
                if let Some(int) = internal.as_ref().filter(|_| skip_internal)
                    && d.mirror.as_deref() == Some(int.name.as_str())
                {
                    d.mirror = None;
                    (d.x, d.y) = (int.x, int.y);
                    self.unmirrored.push(d.name.clone());
                }
                d
            })
            .collect();
        let to_apply: Vec<Monitor> = desired
            .iter()
            .zip(monitors.iter().filter(|m| !m.is_virtual()))
            .filter(|(d, actual)| !same(d, actual))
            .filter(|(d, _)| !(skip_internal && d.is_internal()))
            .map(|(d, _)| d.clone())
            .collect();
        // Nunca dejar Hyprland sin ninguna salida activa: estado final de cada monitor
        // = el deseado si se va a aplicar, o el actual si no se toca.
        let would_be_active = monitors.iter().filter(|m| !m.is_virtual()).any(|actual| {
            to_apply
                .iter()
                .find(|d| d.name == actual.name)
                .map_or(!actual.disabled, |d| !d.disabled)
        });
        if !to_apply.is_empty() && would_be_active {
            clamshell::log(&format!(
                "{} ({}): aplicando {} monitor(es)",
                if plan.from_profile {
                    "perfil conocido"
                } else {
                    "combinación nueva"
                },
                key(&physical(&monitors)),
                to_apply.len()
            ));
            config::apply_partial(hypr, &to_apply)?;
        }
        db.save()?;
        Ok(!to_apply.is_empty())
    }
}
