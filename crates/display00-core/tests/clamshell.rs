use display00_core::clamshell::{Action, Action::*, Input, decide};
use display00_core::lid::Lid;

fn inp(
    lid: Lid,
    changed: bool,
    ext: bool,
    idis: bool,
    dpms_on: bool,
    by_us: bool,
    dpms_by_us: bool,
) -> Input {
    Input {
        lid,
        lid_changed: changed,
        external_active: ext,
        internal_disabled: idis,
        internal_dpms_on: dpms_on,
        disabled_by_us: by_us,
        dpms_off_by_us: dpms_by_us,
    }
}

fn d(i: Input) -> Vec<Action> {
    decide(&i)
}

#[test]
fn closed_with_external() {
    // Interna activa: se desactiva.
    assert_eq!(
        d(inp(Lid::Closed, true, true, false, true, false, false)),
        vec![Disable]
    );
    assert_eq!(
        d(inp(Lid::Closed, false, true, false, false, false, false)),
        vec![Disable]
    );
    // Ya desactivada: nada (y nunca bloquea con externo).
    assert_eq!(
        d(inp(Lid::Closed, true, true, true, false, true, false)),
        vec![]
    );
    assert_eq!(
        d(inp(Lid::Closed, false, true, true, false, true, false)),
        vec![]
    );
}

#[test]
fn closed_without_external_never_leaves_zero_outputs() {
    // Interna desactivada y sin externo: se reactiva (apagada por DPMS) y se bloquea.
    let a = d(inp(Lid::Closed, false, false, true, false, true, false));
    assert_eq!(a, vec![Lock, Enable, DpmsOff]);
    assert!(!a.contains(&Disable));
    // Tapa recién cerrada, interna activa y encendida: bloquear y apagar pantalla.
    assert_eq!(
        d(inp(Lid::Closed, true, false, false, true, false, false)),
        vec![Lock, DpmsOff]
    );
    // Interna activa, ya apagada, sin cambio de tapa: nada.
    assert_eq!(
        d(inp(Lid::Closed, false, false, false, false, false, true)),
        vec![]
    );
    // Interna activa y encendida sin cambio: solo apagar (no bloquear de nuevo).
    assert_eq!(
        d(inp(Lid::Closed, false, false, false, true, false, false)),
        vec![DpmsOff]
    );
    // Tapa recién cerrada pero ya apagada: bloquear solo.
    assert_eq!(
        d(inp(Lid::Closed, true, false, false, false, false, false)),
        vec![Lock]
    );
}

#[test]
fn closed_never_disables_without_external() {
    for changed in [false, true] {
        for idis in [false, true] {
            for dpms in [false, true] {
                for us in [false, true] {
                    let a = d(inp(Lid::Closed, changed, false, idis, dpms, us, us));
                    assert!(!a.contains(&Disable), "{a:?}");
                    assert!(!a.contains(&DpmsOn), "{a:?}");
                }
            }
        }
    }
}

#[test]
fn open_restores_what_we_disabled() {
    assert_eq!(
        d(inp(Lid::Open, true, true, true, false, true, false)),
        vec![Enable, DpmsOn]
    );
    assert_eq!(
        d(inp(Lid::Open, false, true, true, false, true, false)),
        vec![Enable, DpmsOn]
    );
    assert_eq!(
        d(inp(Lid::Open, false, false, true, false, true, false)),
        vec![Enable, DpmsOn]
    );
    // Tapa recién abierta: se reactiva aunque no la desactivásemos nosotros.
    assert_eq!(
        d(inp(Lid::Open, true, false, true, false, false, false)),
        vec![Enable, DpmsOn]
    );
}

#[test]
fn open_respects_user_disabled_internal() {
    // El usuario la desactivó y la tapa no ha cambiado: no se toca.
    assert_eq!(
        d(inp(Lid::Open, false, true, true, false, false, false)),
        vec![]
    );
}

#[test]
fn open_dpms() {
    assert_eq!(
        d(inp(Lid::Open, false, false, false, false, false, true)),
        vec![DpmsOn]
    );
    assert_eq!(
        d(inp(Lid::Open, true, false, false, false, false, false)),
        vec![DpmsOn]
    );
    assert_eq!(
        d(inp(Lid::Open, false, false, false, false, false, false)),
        vec![]
    );
    assert_eq!(
        d(inp(Lid::Open, false, true, false, true, false, false)),
        vec![]
    );
    assert_eq!(
        d(inp(Lid::Open, true, true, false, true, false, true)),
        vec![]
    );
}

#[test]
fn decide_is_total_and_consistent() {
    for lid in [Lid::Open, Lid::Closed] {
        for bits in 0u8..64 {
            let b = |n: u8| bits & (1 << n) != 0;
            let a = d(inp(lid, b(0), b(1), b(2), b(3), b(4), b(5)));
            // Nunca acciones contradictorias.
            assert!(!(a.contains(&Enable) && a.contains(&Disable)), "{a:?}");
            assert!(!(a.contains(&DpmsOn) && a.contains(&DpmsOff)), "{a:?}");
            if lid == Lid::Open {
                assert!(
                    !a.contains(&Disable) && !a.contains(&Lock) && !a.contains(&DpmsOff),
                    "{a:?}"
                );
            }
        }
    }
}
