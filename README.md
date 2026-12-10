# Display00

Gestor de pantallas para **Hyprland**, ligero y 100 % local. Backend en **Rust** y frontend en **React + TypeScript**, empaquetado con **Tauri 2** (usa el WebKitGTK del sistema, sin Chromium embebido).

## Funciones actuales

- Lee los monitores con `hyprctl monitors all -j`.
- Lienzo con los monitores a escala, arrastrables y con ajuste a los bordes.
- Panel para modo, posición, escala, rotación, VRR y activar o desactivar cada monitor.
- Vista previa de la configuración en formato `monitors.lua` (Hyprland ≥ 0.55) y `monitors.conf`. Todavía no escribe ni aplica nada.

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
# binario: src-tauri/target/release/display00
```

## Estructura

```
src/                 Frontend React
  components/        LayoutCanvas (lienzo), MonitorPanel (propiedades)
  lib/               Tipos y llamadas al backend
src-tauri/src/
  lib.rs             Comandos Tauri expuestos al frontend
  hyprland.rs        Lectura de monitores y generación de configuración
```
