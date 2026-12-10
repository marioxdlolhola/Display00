# Display00

Gestor de pantallas para **Hyprland**, ligero y 100 % local. Backend en **Rust** y frontend en **React + TypeScript**, empaquetado con **Tauri 2** (usa el WebKitGTK del sistema, sin Chromium embebido).

## Funciones actuales

- Lee los monitores con `hyprctl monitors all -j`.
- Lienzo con los monitores a escala, arrastrables y con ajuste a los bordes.
- Panel para modo, posición, escala, rotación, VRR y activar o desactivar cada monitor.
- **Modo tapa** (en la pantalla interna): al cerrar la tapa con un monitor HDMI/DisplayPort activo, ese pasa a ser el único. Si se apaga el externo con la tapa cerrada, el equipo sigue encendido y todo se recupera al encender un monitor o abrir la tapa. Lo gestiona el daemon `display00d`.
- **Aplicar cambios** en caliente con confirmación al estilo Windows: si no se confirma en 15 s se revierte solo (la cuenta atrás corre en el backend, funciona aunque te quedes sin imagen).
- Al confirmar se guarda en `~/.config/hypr/monitors.lua` (o `monitors.conf`), con copia `.bak`, conservando las reglas de monitores que no estén conectados.
- Vista previa de la configuración en formato Lua y conf.

## Requisitos (Arch)

```sh
sudo pacman -S rust nodejs pnpm webkit2gtk-4.1
```

## Desarrollo

```sh
pnpm install
pnpm tauri dev
```

## Compilar

```sh
pnpm tauri build --no-bundle
# app:    target/release/display00
# daemon: target/release/display00d (lo compila el propio build)
```

## Modo tapa (`display00d`)

Daemon mínimo (~0,5 MB, ~2 MB de RAM, sin interfaz) que se instala como servicio de usuario al activar la opción en la app:

- Binario: `~/.local/share/display00/display00d`
- Servicio: `~/.config/systemd/user/display00d.service`
- Estado: `~/.local/state/display00/clamshell.json`
- Ajustes: `~/.config/display00/settings.json` (bloqueo de sesión y comando de bloqueo)
- Logs: `journalctl --user -u display00d -f`

| Tapa    | Monitor externo activo | Pantalla interna                          |
|---------|------------------------|-------------------------------------------|
| cerrada | sí                     | desactivada (el externo queda como único) |
| cerrada | no                     | activa con DPMS apagado (nunca 0 salidas) y sesión bloqueada (opcional) |
| abierta | —                      | activa y encendida                        |

Escucha los eventos de monitores de Hyprland, lee la tapa en ACPI y recalcula el estado completo en cada cambio (y cada 5 s), así que no depende de no perderse ningún evento. Mientras corre bloquea la acción de tapa de logind, de modo que cerrar la tapa nunca suspende el equipo.

## Estructura

```
src/                 Frontend React
  components/        LayoutCanvas (lienzo), MonitorPanel (propiedades)
  lib/               Tipos y llamadas al backend
src-tauri/src/lib.rs Comandos Tauri expuestos al frontend
crates/display00-core/
  ipc.rs             Socket IPC de Hyprland y `hyprctl eval`
  monitor.rs         Modelo de monitor
  config.rs          Generación de monitors.lua / monitors.conf
  lid.rs             Estado de la tapa (ACPI)
  clamshell.rs       Lógica del modo tapa (con tests)
  service.rs         Instalación del servicio systemd de usuario
crates/display00d/   Daemon del modo tapa
```

> Si tu configuración de Hyprland ya tiene binds `switch:on/off:Lid Switch`, desactívalos: la app avisa si los detecta.
