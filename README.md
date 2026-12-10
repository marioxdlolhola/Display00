# Display00

<p align="center"><img src="assets/logo.svg" width="128" alt="Display00"></p>

Gestor de pantallas para **Hyprland**, ligero y 100 % local. Backend en **Rust** y frontend en **React + TypeScript**, empaquetado con **Tauri 2** (usa el WebKitGTK del sistema, sin Chromium embebido).

## Funciones actuales

- **Memoria de monitores**: cada monitor (identificado por su EDID: fabricante, modelo y nº de serie) recuerda su resolución, refresco, escala, rotación, VRR y su última posición X/Y; cada combinación de monitores recuerda su disposición exacta. Al conectar un monitor nuevo se configura a su **máxima resolución y máxima tasa de refresco** y se coloca a la derecha.

- Lee los monitores con `hyprctl monitors all -j`.
- Lienzo con los monitores a escala, arrastrables y con ajuste a los bordes.
- Panel por secciones (imagen, posición, tapa) con resolución y frecuencia separadas, escala en %, VRR y activar o desactivar cada pantalla.
- **Duplicar pantalla** (solo en pantallas externas): una pantalla HDMI/DP puede mostrar lo mismo que la del portátil u otra externa. Si duplica la del portátil y se cierra la tapa, pasa a ser la principal y vuelve a duplicar al abrirla.
- **Tema claro y oscuro** (o "Sistema", que sigue al escritorio), desde Ajustes o el botón de la barra superior.
- **Imán al colocar pantallas**: se enganchan a bordes, alineaciones y centros (con guías), y al soltar nunca quedan sueltas ni solapadas. Con **Ctrl** se mueven libremente.
- **Colores intactos por HDMI**: los modos "de televisión" (60 o 120 Hz exactos) hacen que la gráfica envíe rango de color limitado y el negro se vea gris. Display00 usa siempre el modo equivalente de PC (119,98 Hz) o, si no existe, un modeline CVT con borrado reducido.
- **Teclado**: flechas para mover la pantalla seleccionada (Mayús = 100 px), Ctrl+S / Ctrl+Intro aplica, Ctrl+Z deshace, Esc descarta. Botón **Organizar** para colocar las pantallas en fila sin huecos.
- **Escalas válidas**: solo se ofrecen las que Hyprland acepta para el modo actual, con la resolución resultante.
- **Tapa sin parpadeos**: al desconectar y reconectar el monitor externo con la tapa cerrada, se espera 3 s antes de encender la pantalla del portátil, y el bloqueo solo se lanza con las pantallas estables y si no hay ya uno activo.
- **Tiempo real**: la app refleja al instante los cambios de monitores y de la tapa, sin perder lo que estés editando.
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

## Servicio `display00d`

Daemon mínimo (~0,5 MB, ~2 MB de RAM, sin interfaz) que se instala como servicio de usuario cuando hay alguna función activa (Ajustes → autoconfiguración, o el modo tapa en la pantalla interna):

- Binario: `~/.local/share/display00/display00d`
- Servicio: `~/.config/systemd/user/display00d.service`
- Estado: `~/.local/state/display00/clamshell.json`
- Ajustes: `~/.config/display00/settings.json`
- Monitores y disposiciones recordadas: `~/.config/display00/monitors.json`
- Logs: `journalctl --user -u display00d -f`

### Autoconfiguración

Solo actúa cuando cambia el conjunto de monitores conectados (nunca pisa lo que estés probando en la app):

1. Si esa combinación ya tiene disposición guardada, se restaura tal cual.
2. Si no, cada monitor conocido recupera su configuración y cada monitor nuevo se pone a la máxima resolución y, dentro de ella, la máxima tasa de refresco. Los que no estaban vuelven a su última posición X/Y si no se solapa con otro; si no, se colocan a la derecha. El resultado se guarda.
3. Al confirmar cambios en la app, se guardan para esa combinación.

La primera vez importa la configuración actual y la de `monitors.lua`, sin cambiar nada.

### Modo tapa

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
