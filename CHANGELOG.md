# Registro de cambios

Todos los cambios relevantes de Display00 se documentan en este archivo.
El formato sigue [Keep a Changelog](https://keepachangelog.com/es-ES/1.1.0/).

## [0.4.1] - 2026-12-10

### Correcciones

- El servicio ya no reaplica la configuración en bucle cuando Hyprland no acepta un ajuste; se recuerda el estado real.
- El servicio ya no deja procesos huérfanos al reiniciarse.
- La app ya no cambia la ruta del servicio en instalaciones locales.
- Una pantalla nueva conectada antes de iniciar sesión ya no se superpone a las demás.

### Mejoras

- El servicio configura y recuerda las pantallas nuevas aunque la app esté cerrada.

## [0.4.0] - 2026-12-10

### Novedades

- Servicio siempre activo: se habilita al instalar y se inicia con la sesión.
- Al conectar pantallas aplica la mejor configuración y recuerda cada una.
- Aprende los cambios de pantallas hechos fuera de la app.
- Reaplica tu configuración tras recargar Hyprland.
- Mantiene al día el archivo de monitores.
- Actualizaciones automáticas firmadas, con la sección **Actualizaciones** en Ajustes.
- Ventana de **Novedades** al actualizar a una versión nueva.

### Mejoras

- Las actualizaciones se adaptan a cada instalación: temporizador del sistema en `.deb` y `.rpm`, segundo plano en AppImage e instalación local, y aviso en AUR y Nix.

## [0.3.0] - 2026-12-10

### Novedades

- Autoconfiguración: Display00 pasa a gestionar los monitores de Hyprland.
- Desactiva las reglas de monitores anteriores comentándolas, sin borrarlas y con copia de seguridad.
- Propone la mejor configuración con confirmación de 15 s.
- Restaurar configuración anterior: deja los archivos exactamente como estaban.
- Asistente de primer arranque.
- Pantalla informativa cuando Hyprland no está en ejecución.
- Botón de autoconfiguración en la barra superior.

### Mejoras

- Todo o nada: si algo falla, tu configuración queda intacta.

## [0.2.1] - 2026-12-10

### Novedades

- El comando `display00` abre la app desde el terminal sin bloquearlo.
- Opciones `--foreground`, `--version` y `--help`.
- `install.sh` permite instalar la AppImage como comando con su icono (`--appimage`).

### Mejoras

- Aviso si `~/.local/bin` no está en el `PATH`.
- Documentación de cómo abrir la app con cada método de instalación.

## [0.2.0] - 2026-12-10

### Novedades

- Compatible con Hyprland con configuración Lua y clásica, y con versiones antiguas.
- Paquetes `.deb`, `.rpm`, AppImage, AUR, flake de Nix, script de instalación y `tar.gz`.
- Sección **Sistema** en Ajustes.
- Bloqueo con `hyprlock` como alternativa en el modo tapa.
- Documentación completa y licencia MIT.

### Mejoras

- El servicio se adapta a cada sistema: paquete, NixOS, unidad propia o autoarranque XDG.
- Aviso en la interfaz si falta la línea que carga el archivo de monitores.
- El modo tapa se oculta en equipos sin tapa.

## [0.1.0] - 2026-12-10

### Novedades

- Primera versión: lienzo para colocar y configurar pantallas en Hyprland.
- Aplicar cambios con confirmación y reversión automática en 15 s.
- Modo tapa con bloqueo de sesión opcional.
- Memoria por monitor: recuerda resolución, refresco, escala, rotación y disposición.
- Autoconfiguración al conectar pantallas nuevas.
- Actualización en tiempo real de monitores y tapa.
- Duplicar pantalla (mirror) en pantallas externas.
- Modo claro y oscuro, con opción Sistema.
- Atajos de teclado: flechas, Ctrl+S, Ctrl+Z y Esc.
- Nuevo logo.

### Mejoras

- Imán más fuerte al colocar pantallas; con Ctrl se mueven libremente.
- Interfaz reorganizada con pestañas por pantalla y barra flotante de Aplicar y Descartar.
- Solo se ofrecen escalas válidas para cada resolución.
- Tapa sin parpadeos y menor consumo en reposo.

### Correcciones

- Por HDMI se usan modos de PC para que el negro no se vea gris.
- Los archivos de ajustes corruptos ya no reinician la configuración.
- Falso aviso de cambios sin aplicar al llegar un evento.
- Texto recortado en los desplegables.
