//! Generación de configuración de monitores.

use crate::monitor::Monitor;

/// Formato Lua (Hyprland >= 0.55).
pub fn to_lua(monitors: &[Monitor]) -> String {
    let mut s = String::from("-- Generado por Display00\n\n");
    for m in monitors {
        s.push_str("hl.monitor({\n");
        s.push_str(&format!("    output = \"{}\",\n", m.output_id()));
        if m.disabled {
            s.push_str("    disabled = true\n");
        } else {
            s.push_str(&format!("    mode = \"{}\",\n", m.mode()));
            s.push_str(&format!("    position = \"{}x{}\",\n", m.x, m.y));
            s.push_str(&format!("    scale = {:.2},\n", m.scale));
            if m.transform != 0 {
                s.push_str(&format!("    transform = {},\n", m.transform));
            }
            s.push_str(&format!("    vrr = {}\n", u8::from(m.vrr)));
        }
        s.push_str("})\n");
    }
    s
}

/// Formato clásico `hyprland.conf`.
pub fn to_conf(monitors: &[Monitor]) -> String {
    let mut s = String::from("# Generado por Display00\n\n");
    for m in monitors {
        if m.disabled {
            s.push_str(&format!("monitor={},disable\n", m.output_id()));
        } else {
            s.push_str(&format!(
                "monitor={},{},{}x{},{:.2},transform,{},vrr,{}\n",
                m.output_id(),
                m.mode(),
                m.x,
                m.y,
                m.scale,
                m.transform,
                u8::from(m.vrr)
            ));
        }
    }
    s
}
