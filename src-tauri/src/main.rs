// Prevents additional console window on Windows in release, DO NOT REMOVE!!
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    // WebKitGTK: el renderizador DMA-BUF consume ~35 MB más sin aportar nada a esta app.
    // Se respeta el valor si el usuario ya lo ha definido.
    if std::env::var_os("WEBKIT_DISABLE_DMABUF_RENDERER").is_none() {
        // SAFETY: se ejecuta al inicio, antes de crear ningún hilo.
        unsafe { std::env::set_var("WEBKIT_DISABLE_DMABUF_RENDERER", "1") };
    }
    display00_lib::run()
}
