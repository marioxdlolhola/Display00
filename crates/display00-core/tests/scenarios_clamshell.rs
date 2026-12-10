//! Escenarios del modo tapa: secuencias de `decide_timed` sobre un mundo simulado.
use display00_core::clamshell::{
    Action, Action::*, GRACE, Input, SETTLE, Timing, decide, decide_timed,
};
use display00_core::lid::Lid;
use std::time::Duration;

#[derive(Clone, Copy)]
struct World {
    lid: Lid,
    ext: bool,
    internal_disabled: bool,
    dpms_on: bool,
    by_us: bool,
    dpms_by_us: bool,
    lid_changed: bool,
    absent: Duration,
    stable: Duration,
    lock_pending: bool,
}

impl World {
    fn new(lid: Lid, ext: bool) -> Self {
        World {
            lid,
            ext,
            internal_disabled: false,
            dpms_on: true,
            by_us: false,
            dpms_by_us: false,
            lid_changed: false,
            absent: Duration::ZERO,
            stable: Duration::from_secs(60),
            lock_pending: false,
        }
    }

    /// Un tick de `dt`; aplica las acciones y las devuelve.
    fn tick(&mut self, dt: Duration) -> Vec<Action> {
        if self.ext {
            self.absent = Duration::ZERO;
        } else {
            self.absent += dt;
        }
        self.stable += dt;
        let i = Input {
            lid: self.lid,
            lid_changed: self.lid_changed,
            external_active: self.ext,
            internal_disabled: self.internal_disabled,
            internal_dpms_on: self.dpms_on,
            disabled_by_us: self.by_us,
            dpms_off_by_us: self.dpms_by_us,
        };
        let t = Timing {
            external_absent: self.absent,
            stable_for: self.stable,
            lock_pending: self.lock_pending,
        };
        let acts = decide_timed(&i, &t);
        self.lid_changed = false;
        for a in &acts {
            match a {
                Disable => {
                    self.internal_disabled = true;
                    self.by_us = true;
                    self.stable = Duration::ZERO;
                }
                Enable => {
                    self.internal_disabled = false;
                    self.stable = Duration::ZERO;
                }
                DpmsOff => {
                    self.dpms_on = false;
                    self.dpms_by_us = true;
                }
                DpmsOn => {
                    self.dpms_on = true;
                    self.dpms_by_us = false;
                }
                Lock => self.lock_pending = false,
            }
        }
        acts
    }

    fn close_lid(&mut self) {
        self.lid = Lid::Closed;
        self.lid_changed = true;
    }
    fn open_lid(&mut self) {
        self.lid = Lid::Open;
        self.lid_changed = true;
    }
}

const S: Duration = Duration::from_secs(1);

#[test]
fn lid_close_with_hdmi_disables_internal_once() {
    let mut w = World::new(Lid::Open, true);
    assert!(w.tick(S).is_empty());
    w.close_lid();
    assert_eq!(w.tick(S), vec![Disable]);
    for _ in 0..50 {
        assert!(w.tick(S).is_empty(), "no debe repetir acciones");
    }
    assert!(w.internal_disabled);
}

#[test]
fn never_locks_while_external_active() {
    let mut w = World::new(Lid::Open, true);
    w.lock_pending = true;
    w.close_lid();
    for _ in 0..20 {
        assert!(!w.tick(S).contains(&Lock));
    }
}

#[test]
fn hdmi_unplug_with_lid_closed_waits_grace_then_enables() {
    let mut w = World::new(Lid::Open, true);
    w.close_lid();
    w.tick(S);
    w.ext = false;
    w.lock_pending = true;
    // Dentro de la gracia no se toca nada.
    let step = Duration::from_millis(500);
    let mut elapsed = Duration::ZERO;
    while elapsed + step < GRACE {
        assert!(w.tick(step).is_empty(), "antes de GRACE ({elapsed:?})");
        elapsed += step;
    }
    // Pasada la gracia: reactivar apagada, una sola vez.
    let a = w.tick(step * 2);
    assert_eq!(a, vec![Enable, DpmsOff]);
    assert!(!w.internal_disabled && !w.dpms_on);
    // Justo tras reactivar las salidas no están quietas: aún no bloquea.
    assert!(!w.tick(Duration::from_millis(100)).contains(&Lock));
    // Pasado SETTLE se bloquea exactamente una vez.
    let mut locks = 0;
    for _ in 0..10 {
        locks += w.tick(S).iter().filter(|a| **a == Lock).count();
    }
    assert_eq!(locks, 1);
}

#[test]
fn replug_within_grace_does_not_flap() {
    let mut w = World::new(Lid::Open, true);
    w.close_lid();
    w.tick(S);
    let mut all = Vec::new();
    w.ext = false;
    all.extend(w.tick(Duration::from_millis(800)));
    all.extend(w.tick(Duration::from_millis(800)));
    w.ext = true;
    for _ in 0..30 {
        all.extend(w.tick(S));
    }
    assert!(all.is_empty(), "parpadeo: {all:?}");
    assert!(w.internal_disabled);
}

#[test]
fn repeated_hdmi_glitches_never_enable_internal() {
    let mut w = World::new(Lid::Open, true);
    w.close_lid();
    w.tick(S);
    for _ in 0..20 {
        w.ext = false;
        assert!(w.tick(Duration::from_millis(1500)).is_empty());
        w.ext = true;
        assert!(w.tick(Duration::from_millis(200)).is_empty());
    }
    assert!(w.internal_disabled);
}

#[test]
fn grace_boundary_is_inclusive() {
    let mut w = World::new(Lid::Closed, false);
    w.internal_disabled = true;
    w.by_us = true;
    w.dpms_on = false;
    assert!(w.tick(GRACE - Duration::from_millis(1)).is_empty());
    assert_eq!(w.tick(Duration::from_millis(1)), vec![Enable, DpmsOff]);
}

#[test]
fn resume_from_suspend_lid_closed_with_external_is_noop() {
    // Antes de dormir: tapa cerrada, externo, interna desactivada por nosotros.
    let mut w = World::new(Lid::Closed, true);
    w.internal_disabled = true;
    w.by_us = true;
    w.dpms_on = false;
    // Al despertar, el tick llega con un salto de horas.
    assert!(w.tick(Duration::from_secs(3 * 3600)).is_empty());
}

#[test]
fn resume_from_suspend_external_gone_lid_closed_enables_internal() {
    let mut w = World::new(Lid::Closed, true);
    w.internal_disabled = true;
    w.by_us = true;
    w.dpms_on = false;
    w.ext = false; // desenchufado durante el sueño
    // Con un salto grande de tiempo ya cuenta como pasado el periodo de gracia.
    let a = w.tick(Duration::from_secs(3600));
    assert_eq!(a, vec![Enable, DpmsOff]);
}

#[test]
fn lid_open_after_clamshell_restores_internal() {
    let mut w = World::new(Lid::Open, true);
    w.close_lid();
    w.tick(S);
    w.open_lid();
    assert_eq!(w.tick(S), vec![Enable, DpmsOn]);
    assert!(w.tick(S).is_empty());
    assert!(!w.internal_disabled && w.dpms_on);
}

#[test]
fn lid_open_with_mirror_configured_still_restores_internal() {
    // La configuración de espejo vive en perfiles; para el modo tapa solo importa que la
    // interna se reactive al abrir (y no se vuelva a tocar).
    let mut w = World::new(Lid::Closed, true);
    w.internal_disabled = true;
    w.by_us = true;
    w.open_lid();
    assert_eq!(w.tick(S), vec![Enable, DpmsOn]);
    for _ in 0..10 {
        assert!(w.tick(S).is_empty());
    }
}

#[test]
fn lid_open_respects_user_disabled_internal() {
    // La interna está desactivada por decisión del usuario (no por nosotros) y la tapa
    // ya llevaba abierta: no se reactiva.
    let mut w = World::new(Lid::Open, true);
    w.internal_disabled = true;
    w.by_us = false;
    for _ in 0..10 {
        assert!(w.tick(S).is_empty());
    }
}

#[test]
fn lid_open_restores_dpms_we_turned_off() {
    let mut w = World::new(Lid::Open, false);
    w.dpms_on = false;
    w.dpms_by_us = true;
    assert_eq!(w.tick(S), vec![DpmsOn]);
    assert!(w.tick(S).is_empty());
}

#[test]
fn lid_close_without_external_dpms_off_and_lock_after_settle() {
    let mut w = World::new(Lid::Open, false);
    w.lock_pending = true;
    w.close_lid();
    w.stable = Duration::ZERO;
    let a = w.tick(Duration::from_millis(100));
    assert_eq!(a, vec![DpmsOff], "sin SETTLE no se bloquea");
    let a = w.tick(SETTLE);
    assert_eq!(a, vec![Lock]);
    assert!(w.tick(S).is_empty());
}

#[test]
fn decide_timed_never_emits_lock_from_plain_decide() {
    // `decide` sí incluye Lock; `decide_timed` solo con lock pendiente.
    let i = Input {
        lid: Lid::Closed,
        lid_changed: true,
        external_active: false,
        internal_disabled: false,
        internal_dpms_on: true,
        disabled_by_us: false,
        dpms_off_by_us: false,
    };
    assert!(decide(&i).contains(&Lock));
    let t = Timing {
        external_absent: S,
        stable_for: Duration::from_secs(60),
        lock_pending: false,
    };
    assert!(!decide_timed(&i, &t).contains(&Lock));
}

#[test]
fn exhaustive_no_action_pairs_conflict_and_never_zero_outputs() {
    // Sobre todas las combinaciones: nunca Disable sin externo, nunca Enable+Disable.
    for lid in [Lid::Open, Lid::Closed] {
        for bits in 0u32..128 {
            let b = |n: u32| bits & (1 << n) != 0;
            let i = Input {
                lid,
                lid_changed: b(0),
                external_active: b(1),
                internal_disabled: b(2),
                internal_dpms_on: b(3),
                disabled_by_us: b(4),
                dpms_off_by_us: b(5),
            };
            for (absent, pending) in [(0, false), (10, true)] {
                let t = Timing {
                    external_absent: Duration::from_secs(absent),
                    stable_for: Duration::from_secs(60),
                    lock_pending: pending,
                };
                let a = decide_timed(&i, &t);
                assert!(
                    !(a.contains(&Enable) && a.contains(&Disable)),
                    "{i:?} {a:?}"
                );
                if !i.external_active {
                    assert!(!a.contains(&Disable), "dejaría sin salidas: {i:?} {a:?}");
                }
                if i.external_active {
                    assert!(!a.contains(&Lock), "{i:?} {a:?}");
                }
            }
        }
    }
}
