#!/usr/bin/env bash
# Display00 source installer.
#   ./scripts/install.sh [--system] [--yes] [--no-deps] [--uninstall] [--appimage PATH]
# Default prefix: ~/.local ; --system: /usr/local (uses sudo).
# --appimage PATH installs that AppImage as the 'display00' command (+ desktop file and icon).
# Inside the release tarball (prebuilt display00/display00d next to this script) nothing
# is built: the binaries are just installed.
# After installing, the user service is enabled + started (systemd) or an XDG autostart
# entry is written (no systemd). An install-kind marker ('local'; 'appimage' for --appimage) tells the
# daemon how to update itself. --appimage: the app itself runs ensure-service on first launch
# (the AppImage embeds display00d; nothing else is set up here).
set -euo pipefail

YES=0 SYSTEM=0 UNINSTALL=0 DEPS=1 APPIMAGE_SRC=""
while (($#)); do
  a="$1"; shift
  case "$a" in
    --appimage)
      (($#)) || { echo "--appimage needs a PATH" >&2; exit 2; }
      APPIMAGE_SRC="$1"; shift ;;
    -y|--yes) YES=1 ;;
    --system) SYSTEM=1 ;;
    --uninstall) UNINSTALL=1 ;;
    --no-deps) DEPS=0 ;;
    -h|--help) sed -n '2,5p' "$0"; exit 0 ;;
    *) echo "Unknown option: $a" >&2; exit 2 ;;
  esac
done

HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
PREBUILT=0
if [[ -x $HERE/display00 && -x $HERE/display00d ]]; then
  PREBUILT=1
  ROOT="$HERE"
  BIN_DIR="$HERE"
  UNIT_SRC="$HERE/display00d.service"
  DESKTOP_SRC="$HERE/display00.desktop"
  SVG_SRC="$HERE/icons/display00.svg"
  ICON_DIR="$HERE/icons"
else
  ROOT="$(cd "$HERE/.." && pwd)"
  BIN_DIR="$ROOT/target/release"
  UNIT_SRC="$ROOT/packaging/systemd/display00d.service"
  DESKTOP_SRC="$ROOT/packaging/display00.desktop"
  SVG_SRC="$ROOT/assets/logo.svg"
  ICON_DIR="$ROOT/src-tauri/icons"
fi
if ((SYSTEM)); then PREFIX=/usr/local; SUDO=sudo; else PREFIX="$HOME/.local"; SUDO=; fi
[[ $(id -u) -eq 0 ]] && SUDO=
if ((SYSTEM)); then UNITDIR=/etc/systemd/user; else UNITDIR="${XDG_CONFIG_HOME:-$HOME/.config}/systemd/user"; fi

MARKER_DIR="$PREFIX/share/display00"
AUTOSTART="${XDG_CONFIG_HOME:-$HOME/.config}/autostart/display00d.desktop"

say() { printf '\033[1m==> %s\033[0m\n' "$*"; }
have() { command -v "$1" >/dev/null 2>&1; }
confirm() {
  ((YES)) && return 0
  local r; read -r -p "$1 [y/N] " r || return 1
  [[ $r =~ ^[Yy] ]]
}
# Atomic install of a binary: copy next to the target, then rename over it (a kill or a
# full disk never leaves a truncated executable; running processes keep the old inode).
install_bin() {
  $SUDO install -Dm755 "$1" "$2.new.$$"
  $SUDO mv -f "$2.new.$$" "$2"
}
as_root() { if ((EUID == 0)); then "$@"; else sudo "$@"; fi; }

ICON_SIZES=(32 64 128)

uninstall() {
  say "Removing Display00 from $PREFIX"
  if have systemctl; then
    systemctl --user disable --now display00d.service 2>/dev/null || true
    ((SYSTEM)) && as_root systemctl --global disable display00d.service 2>/dev/null || true
  fi
  rm -f "$AUTOSTART"
  # Daemon started without systemd (pid file) or copied by the app.
  local pidf="${XDG_RUNTIME_DIR:-/tmp}/display00d.pid" pid
  if [[ -r $pidf ]] && pid=$(<"$pidf") && [[ $pid =~ ^[0-9]+$ ]] \
     && [[ $(cat "/proc/$pid/comm" 2>/dev/null) == display00d ]]; then
    kill "$pid" 2>/dev/null || true
  fi
  rm -f "$pidf"
  rm -f "$HOME/.local/share/display00/display00d" "$HOME/.local/share/display00/display00d.new" \
    "$HOME/.config/systemd/user/display00d.service"
  rmdir "$HOME/.local/share/display00" 2>/dev/null || true
  rm -rf "$HOME/.cache/display00" "${XDG_STATE_HOME:-$HOME/.local/state}/display00"
  $SUDO rm -f "$PREFIX/bin/display00" "$PREFIX/bin/display00d" \
    "$PREFIX/share/applications/display00.desktop" \
    "$PREFIX/share/icons/hicolor/scalable/apps/display00.svg" \
    "$UNITDIR/display00d.service"
  for s in "${ICON_SIZES[@]}" 512; do
    $SUDO rm -f "$PREFIX/share/icons/hicolor/${s}x${s}/apps/display00.png"
  done
  $SUDO rm -f "$MARKER_DIR/install-kind"
  rm -f "$HOME/.local/share/display00/appimage-path"
  $SUDO rm -rf "$PREFIX/share/display00"
  have systemctl && systemctl --user daemon-reload 2>/dev/null || true
  say "Done."
}

if ((UNINSTALL)); then uninstall; exit 0; fi

install_deps() {
  local pm="" pkgs=""
  if have apt-get; then
    pm="apt-get install -y"
    pkgs="build-essential curl wget file pkg-config libwebkit2gtk-4.1-dev libgtk-3-dev libssl-dev libayatana-appindicator3-dev librsvg2-dev libxdo-dev git"
  elif have dnf; then
    pm="dnf install -y"
    pkgs="gcc gcc-c++ make curl wget file pkgconf-pkg-config webkit2gtk4.1-devel gtk3-devel openssl-devel librsvg2-devel libxdo-devel git"
  elif have zypper; then
    pm="zypper install -y"
    pkgs="gcc gcc-c++ make curl wget file pkg-config webkit2gtk3-devel gtk3-devel libopenssl-devel librsvg-devel xdotool-devel git"
  elif have pacman; then
    pm="pacman -S --needed --noconfirm"
    pkgs="base-devel curl wget file pkgconf webkit2gtk-4.1 gtk3 openssl librsvg xdotool git"
  elif have xbps-install; then
    pm="xbps-install -Sy"
    pkgs="base-devel curl wget file pkg-config webkit2gtk-devel gtk+3-devel openssl-devel librsvg-devel xdotool-devel git"
  elif have emerge; then
    pm="emerge --noreplace"
    pkgs="net-libs/webkit-gtk:4.1 x11-libs/gtk+:3 dev-libs/openssl gnome-base/librsvg x11-misc/xdotool dev-vcs/git"
  elif have nix-shell || have nix; then
    say "Nix detected: use 'nix run .#default' / 'nix develop' (see flake.nix) instead of this script."
    exit 1
  else
    say "Unknown distro: install Rust>=1.88, Node>=20, pnpm, webkit2gtk-4.1 and gtk3 dev packages manually."
    return 0
  fi
  say "Build dependencies: $pkgs"
  if confirm "Install them with sudo $pm ?"; then
    # shellcheck disable=SC2086
    as_root $pm $pkgs
  else
    say "Skipping system dependencies."
  fi
}

ver_ge() { [[ $(printf '%s\n%s\n' "$2" "$1" | sort -V | head -n1) == "$2" ]]; }

ensure_rust() {
  local v=""
  if have rustc; then v=$(rustc --version | awk '{print $2}'); fi
  if [[ -n $v ]] && ver_ge "$v" 1.88.0; then return 0; fi
  say "Rust >= 1.88 required (found: ${v:-none})."
  if have rustup; then
    rustup update stable
  elif confirm "Install rustup (https://rustup.rs) to ~/.cargo ?"; then
    curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y --profile minimal
  else
    echo "Rust is required." >&2; exit 1
  fi
  # shellcheck disable=SC1091
  [[ -f "$HOME/.cargo/env" ]] && . "$HOME/.cargo/env"
}

ensure_node() {
  local major=0
  if have node; then major=$(node -p 'process.versions.node.split(".")[0]'); fi
  if ((major < 20)); then
    echo "Node.js >= 20 is required (found: ${major:-none}). Install it from your distro, nvm or https://nodejs.org" >&2
    exit 1
  fi
  if ! have pnpm; then
    say "Enabling pnpm via corepack"
    if have corepack; then
      corepack enable --install-directory "$HOME/.local/bin" 2>/dev/null || $SUDO corepack enable
      corepack prepare pnpm@latest --activate
    else
      npm install -g pnpm
    fi
  fi
  have pnpm || { echo "pnpm could not be installed." >&2; exit 1; }
}

if ((!PREBUILT)) && [[ -z $APPIMAGE_SRC ]]; then
  ((DEPS)) && install_deps
  export PATH="$HOME/.cargo/bin:$HOME/.local/bin:$PATH"
  ensure_rust
  ensure_node

  cd "$ROOT"
  say "Building (release)"
  pnpm install --frozen-lockfile
  pnpm tauri build --no-bundle
  cargo build --release -p display00d
fi

warn_path() {
  case ":$PATH:" in *":$PREFIX/bin:"*) return 0 ;; esac
  say "WARNING: $PREFIX/bin is not in your PATH, so 'display00' won't be found. Add it:"
  echo "  bash/zsh (~/.bashrc, ~/.zshrc):  export PATH=\"$PREFIX/bin:\$PATH\""
  echo "  fish:                            fish_add_path $PREFIX/bin"
}

if [[ -n $APPIMAGE_SRC ]]; then
  [[ -f $APPIMAGE_SRC ]] || { echo "AppImage not found: $APPIMAGE_SRC" >&2; exit 1; }
  say "Installing AppImage to $PREFIX"
  install_bin "$APPIMAGE_SRC" "$PREFIX/bin/display00"
  $SUDO install -Dm644 "$DESKTOP_SRC" "$PREFIX/share/applications/display00.desktop"
  $SUDO install -Dm644 "$SVG_SRC" "$PREFIX/share/icons/hicolor/scalable/apps/display00.svg"
  $SUDO install -Dm644 "$ICON_DIR/icon.png" "$PREFIX/share/icons/hicolor/512x512/apps/display00.png"
  have gtk-update-icon-cache && $SUDO gtk-update-icon-cache -qtf "$PREFIX/share/icons/hicolor" 2>/dev/null || true
  have update-desktop-database && $SUDO update-desktop-database -q "$PREFIX/share/applications" 2>/dev/null || true
  $SUDO mkdir -p "$MARKER_DIR"
  # "appimage" (not "local"): the updater must replace the AppImage, never use the tarball.
  echo appimage | $SUDO tee "$MARKER_DIR/install-kind" >/dev/null
  # The daemon copy lives in the user's home and does not inherit $APPIMAGE: tell it which
  # AppImage it belongs to (the app rewrites this file on every launch too).
  mkdir -p "$HOME/.local/share/display00"
  printf '%s\n' "$PREFIX/bin/display00" > "$HOME/.local/share/display00/appimage-path"
  say "Installed. Launch 'display00' (it sets up and starts the background service on first run)."
  warn_path
  exit 0
fi

say "Installing to $PREFIX"
install_bin "$BIN_DIR/display00" "$PREFIX/bin/display00"
install_bin "$BIN_DIR/display00d" "$PREFIX/bin/display00d"
$SUDO install -Dm644 "$DESKTOP_SRC" "$PREFIX/share/applications/display00.desktop"
$SUDO install -Dm644 "$SVG_SRC" "$PREFIX/share/icons/hicolor/scalable/apps/display00.svg"
for s in "${ICON_SIZES[@]}"; do
  $SUDO install -Dm644 "$ICON_DIR/${s}x${s}.png" "$PREFIX/share/icons/hicolor/${s}x${s}/apps/display00.png"
done
$SUDO install -Dm644 "$ICON_DIR/icon.png" "$PREFIX/share/icons/hicolor/512x512/apps/display00.png"
$SUDO install -Dm644 "$UNIT_SRC" "$PREFIX/share/display00/display00d.service"
# Unit with the right ExecStart for this prefix; the app only enables/disables it.
$SUDO mkdir -p "$UNITDIR"
while IFS= read -r line || [[ -n $line ]]; do
  if [[ $line == ExecStart=* ]]; then
    exe="${PREFIX//%/%%}/bin/display00d"
    # Same text as service::unit_file() (a Rust test compares them).
    [[ $exe == *[[:space:]]* ]] && exe="\"$exe\""
    line="ExecStart=$exe"
  fi
  printf '%s\n' "$line"
done < "$UNIT_SRC" | $SUDO tee "$UNITDIR/display00d.service" >/dev/null

have gtk-update-icon-cache && $SUDO gtk-update-icon-cache -qtf "$PREFIX/share/icons/hicolor" 2>/dev/null || true
have update-desktop-database && $SUDO update-desktop-database -q "$PREFIX/share/applications" 2>/dev/null || true
echo local | $SUDO tee "$MARKER_DIR/install-kind" >/dev/null

enable_service() {
  if have systemctl && [[ -d /run/systemd/system ]]; then
    if ((SYSTEM)); then as_root systemctl --global enable display00d.service || true; fi
    systemctl --user daemon-reload 2>/dev/null || true
    if ((SYSTEM)); then
      systemctl --user restart --no-block display00d.service 2>/dev/null || true
    else
      systemctl --user enable display00d.service 2>/dev/null || true
      # --no-block: when the daemon updates itself this runs inside its cgroup and the
      # restart would otherwise kill our parent while we still wait for the job.
      systemctl --user restart --no-block display00d.service 2>/dev/null \
        || say "Could not start the user service now; it will start at next login."
    fi
    return 0
  fi
  say "systemd not available: writing XDG autostart entry"
  mkdir -p "$(dirname "$AUTOSTART")"
  local AUTOSTART_EXEC="$PREFIX/bin/display00d"
  [[ $AUTOSTART_EXEC == *" "* ]] && AUTOSTART_EXEC="\"$AUTOSTART_EXEC\""
  cat > "$AUTOSTART" <<EOF2
[Desktop Entry]
Type=Application
Name=Display00 daemon
Exec=$AUTOSTART_EXEC
X-GNOME-Autostart-enabled=true
NoDisplay=true
EOF2
  echo "For Hyprland add to hyprland.conf:  exec-once = $PREFIX/bin/display00d"
}
enable_service

say "Installed. Launch 'display00'."
warn_path
