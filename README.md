<p align="center"><img src="assets/logo.svg" width="128" alt="Display00"></p>

<h1 align="center">Display00</h1>

<p align="center">Gestor de pantallas para <b>Hyprland</b>: ligero, 100 % local y con memoria.</p>

<p align="center">
  <a href="https://github.com/marioxdlolhola/Display00/releases/latest"><img alt="Release" src="https://img.shields.io/github/v/release/marioxdlolhola/Display00"></a>
  <a href="LICENSE"><img alt="Licencia MIT" src="https://img.shields.io/github/license/marioxdlolhola/Display00"></a>
  <a href="https://github.com/marioxdlolhola/Display00/actions/workflows/ci.yml"><img alt="CI" src="https://github.com/marioxdlolhola/Display00/actions/workflows/ci.yml/badge.svg"></a>
</p>

## English summary

Display00 is a lightweight, fully local display-settings app for Hyprland: a Tauri 2 GUI (`display00`) plus a tiny Rust daemon (`display00d`) run as a user service. It remembers each monitor by EDID, auto-configures newly plugged monitors at their max resolution/refresh, offers a safe lid mode (internal screen off when closing the lid with an external monitor), mirroring, snapping layout canvas and Windows-style 15 s confirm-or-revert. Works with Hyprland's Lua config (0.55+) and classic `hyprland.conf`. The UI and docs are in Spanish. Packages (deb, rpm, AppImage, tar.gz, AUR, Nix flake) are on the [Releases page](https://github.com/marioxdlolhola/Display00/releases/latest); see [docs/INSTALL.md](docs/INSTALL.md).

## Qué es

Display00 es una aplicación de ajustes de pantalla para Hyprland. Se compone de:

- **`display00`**: la interfaz gráfica (Tauri 2 + React; usa el WebKitGTK del sistema, sin Chromium embebido).
- **`display00d`**: un daemon mínimo (sin interfaz) que se ejecuta como servicio de usuario y se encarga de la autoconfiguración y del modo tapa.

Todo funciona en local: sin cuentas, sin red, sin telemetría.

## Funciones

**Pantallas y disposición**
- Lienzo con los monitores a escala, arrastrables, con imán a bordes, alineaciones y centros (con guías). **Ctrl** mueve sin imán.
- Resolución y frecuencia separadas, escala en % (solo las válidas para el modo), rotación, VRR y activar/desactivar cada pantalla.
- Botón **Organizar** (pantallas en fila sin huecos) y **deshacer** (Ctrl+Z).
- Aplicar en caliente con confirmación: si no confirmas en **15 s**, se revierte solo (la cuenta atrás corre en el backend, así que funciona aunque te quedes sin imagen).
- Se guarda en `~/.config/hypr/monitors.lua` (o `monitors.conf`) con copia `.bak`, conservando las reglas de monitores desconectados.

**Memoria y autoconfiguración**
- Cada monitor se identifica por su EDID (fabricante, modelo, nº de serie) y recuerda resolución, refresco, escala, rotación, VRR y posición.
- Cada combinación de monitores recuerda su disposición exacta y la restaura al reconectarla.
- Un monitor nuevo se configura a su máxima resolución y máxima tasa de refresco, a la derecha del resto.

**Modo tapa** (portátiles)
- Al cerrar la tapa con un monitor HDMI/DisplayPort activo, ese pasa a ser el único; al abrirla todo vuelve.
- Si se apaga el externo con la tapa cerrada, el equipo **no se suspende**: la interna se reactiva (tras 3 s de gracia) con DPMS apagado y se bloquea la sesión.

**Duplicar pantalla**
- Una pantalla externa puede mostrar lo mismo que la del portátil u otra externa. Con la tapa cerrada pasa a ser la principal y vuelve a duplicar al abrirla.

**Colores HDMI**
- Los modos "de televisión" (60 o 120 Hz exactos) hacen que la gráfica envíe rango limitado y el negro se vea gris. Display00 usa el modo equivalente de PC (119,98 Hz) o, si no existe, un modeline CVT con borrado reducido.

**Interfaz y teclado**
- Tema claro, oscuro o del sistema. Vista previa de la configuración generada (Lua y conf). Atajos: flechas, Mayús, Ctrl+Intro / Ctrl+S, Esc, Ctrl+Z.
- Tiempo real: refleja los cambios de monitores y de la tapa sin perder lo que estés editando.

**Ligereza**
- Daemon de ~0,5 MB y ~2 MB de RAM; lecturas directas por el socket de Hyprland.

## Requisitos

- **Hyprland**: configuración **Lua** en 0.55+ (`hyprland.lua`) o **clásica** (`hyprland.conf`) en versiones anteriores. Se detecta sola.
- **webkit2gtk-4.1** y GTK 3.
- systemd (recomendado) o cualquier otro init: sin systemd se usa autoarranque XDG ([detalles](docs/INSTALL.md#sin-systemd-void-artix-gentoo)).

| Distribución | Formato | Notas |
|---|---|---|
| Debian 12+, Ubuntu 22.04+, Kali, Pop!_OS, Mint | `.deb` | compilado en Ubuntu 22.04 (glibc 2.35) |
| Fedora, openSUSE | `.rpm` | |
| Arch, Manjaro, EndeavourOS | AUR / `makepkg` | el paquete AUR puede no estar publicado aún |
| NixOS / Nix | flake | módulos NixOS y Home Manager |
| Cualquiera | AppImage, tar.gz, `install.sh` | |
| Void, Artix, Gentoo (sin systemd) | AppImage / `install.sh` | sin systemd: [autoarranque XDG](docs/INSTALL.md#sin-systemd-void-artix-gentoo) |

## Instalación rápida

Descarga desde la [última release](https://github.com/marioxdlolhola/Display00/releases/latest) (guía completa y verificación SHA256 en [docs/INSTALL.md](docs/INSTALL.md)):

```sh
# Debian / Ubuntu / Mint / Pop!_OS / Kali
wget https://github.com/marioxdlolhola/Display00/releases/latest/download/Display00_0.2.1_amd64.deb
sudo apt install ./Display00_0.2.1_amd64.deb

# Fedora
sudo dnf install https://github.com/marioxdlolhola/Display00/releases/latest/download/Display00-0.2.1-1.x86_64.rpm

# openSUSE
sudo zypper install --allow-unsigned-rpm https://github.com/marioxdlolhola/Display00/releases/latest/download/Display00-0.2.1-1.x86_64.rpm

# Arch (garantizado, desde el repositorio)
git clone https://github.com/marioxdlolhola/Display00 && cd Display00/packaging/arch && makepkg -si

# NixOS / Nix
nix run github:marioxdlolhola/Display00

# Cualquier distro
wget https://github.com/marioxdlolhola/Display00/releases/latest/download/Display00_0.2.1_amd64.AppImage
chmod +x Display00_0.2.1_amd64.AppImage && ./Display00_0.2.1_amd64.AppImage
```

> Si hay una versión posterior a 0.2.1, cambia el número en el nombre del archivo (consulta la página de la release).

## Abrir Display00

Escribe `display00` en una terminal: la app se abre **desatachada** (la terminal queda libre y no ves el ruido de logs de WebKit). Opciones:

| Opción | Efecto |
|---|---|
| `-f`, `--foreground` | se queda en primer plano y muestra los logs (útil para depurar) |
| `-V`, `--version` | muestra la versión |
| `-h`, `--help` | ayuda |

Si aparece `display00: command not found`, mira [la solución](docs/TROUBLESHOOTING.md#display00-command-not-found).

## Primeros pasos

1. Abre **Display00** desde el menú de aplicaciones o con `display00`.
2. Si aparece el **aviso de include** ("Hyprland no está cargando el archivo de monitores"), pulsa **Añadirlo automáticamente**. Sin esa línea en tu configuración, los cambios se pierden al reiniciar Hyprland.
3. Arrastra las pantallas, cambia resolución, escala, etc. y pulsa **Aplicar** (Ctrl+Intro). Tienes **15 s** para conservar los cambios; si no, se revierte.
4. En un portátil, selecciona la pantalla interna y activa **Apagar al cerrar la tapa** (modo tapa). La app activa el servicio `display00d` por ti.
5. Opcional: en **Ajustes**, la autoconfiguración de monitores recién conectados (activada por defecto).

Guía completa de la interfaz: [docs/USAGE.md](docs/USAGE.md).

## Dónde se guardan los archivos

| Qué | Ruta |
|---|---|
| Disposición de Hyprland | `~/.config/hypr/monitors.lua` (Lua) o `monitors.conf` (clásica), más `.bak` |
| Ajustes | `~/.config/display00/settings.json` |
| Monitores y disposiciones recordadas | `~/.config/display00/monitors.json` |
| Estado del modo tapa | `~/.local/state/display00/clamshell.json` |
| Unidad systemd (si la crea la app) | `~/.config/systemd/user/display00d.service` |
| Copia del daemon (AppImage / compilación local) | `~/.local/share/display00/display00d` |
| Logs | `journalctl --user -u display00d -f` |

## Problemas frecuentes

- **Los cambios se pierden al reiniciar**: falta la línea que carga `monitors.lua`/`monitors.conf` en tu configuración de Hyprland.
- **El portátil se suspende al cerrar la tapa**: revisa que `display00d` esté activo y los binds `switch:Lid Switch`.
- **No aparece el bloqueo de pantalla**: configura el comando de bloqueo en la tarjeta de la tapa.
- **Ventana en blanco (NVIDIA/WebKit)**: prueba `WEBKIT_DISABLE_COMPOSITING_MODE=1 display00`.

Más soluciones en [docs/TROUBLESHOOTING.md](docs/TROUBLESHOOTING.md).

## Compilar desde el código

```sh
git clone https://github.com/marioxdlolhola/Display00 && cd Display00
./scripts/install.sh          # instala dependencias, compila e instala en ~/.local
# o manualmente:
pnpm install && pnpm tauri build --no-bundle   # target/release/{display00,display00d}
```

Entorno de desarrollo, arquitectura y proceso de release: [docs/DEVELOPMENT.md](docs/DEVELOPMENT.md).

## Contribuir

Issues y pull requests son bienvenidos en [GitHub](https://github.com/marioxdlolhola/Display00/issues). Antes de enviar un PR ejecuta `cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace` y `pnpm test:ui` (es lo que comprueba el CI). Al reportar un fallo, adjunta lo indicado en [Reportar errores](docs/TROUBLESHOOTING.md#reportar-errores).

## Documentación

[Instalación](docs/INSTALL.md) · [Uso](docs/USAGE.md) · [Solución de problemas](docs/TROUBLESHOOTING.md) · [Desarrollo](docs/DEVELOPMENT.md)

## Licencia

[MIT](LICENSE) © 2026 marioxdlolhola
