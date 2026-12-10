//! Estado físico de la tapa, leído de ACPI.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lid {
    Open,
    Closed,
}

/// `None` si el equipo no expone la tapa (sobremesa) o no se puede leer.
pub fn state() -> Option<Lid> {
    let dir = std::fs::read_dir("/proc/acpi/button/lid").ok()?;
    // `LID`, `LID0`, `LID1`...: orden estable, el primero legible manda.
    let mut entries: Vec<_> = dir.flatten().map(|e| e.path()).collect();
    entries.sort();
    for entry in entries {
        let Ok(s) = std::fs::read_to_string(entry.join("state")) else {
            continue;
        };
        if s.contains("closed") {
            return Some(Lid::Closed);
        }
        if s.contains("open") {
            return Some(Lid::Open);
        }
    }
    None
}

/// ¿Expone este equipo el estado de la tapa? (Falso en sobremesas y en equipos sin ACPI.)
pub fn available() -> bool {
    state().is_some()
}
