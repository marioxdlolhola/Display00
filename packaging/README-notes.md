# Packaging notes (for docs)

Version 0.2.0. Identifier `net.apfutura.display00`.

## Files
- `src-tauri/tauri.conf.json`: bundle targets deb/rpm/appimage, metadata, extra files (`display00d` to `/usr/bin`, unit to `/usr/lib/systemd/user/display00d.service`; AppImage gets `usr/bin/display00d`).
- `packaging/systemd/display00d.service`: user unit (not enabled by packages; the app enables it).
- `packaging/display00.desktop`: desktop entry (used by install.sh, Arch, tarball; Tauri generates its own `Display00.desktop` for deb/rpm/AppImage).
- `packaging/arch/PKGBUILD` (tag source `v$pkgver`, run `updpkgsums`) and `PKGBUILD-git` (`display00-git`, rename to PKGBUILD for AUR).
- `flake.nix`: `packages.default`, `apps.default|display00d`, `devShells.default`, `nixosModules.default`, `homeManagerModules.default` (`programs.display00.enable`, `.package`, `.hyprlandInclude`).
- `scripts/install.sh`: source install; `--system` (/usr/local, sudo), `--yes`, `--no-deps`, `--uninstall`. User install puts a unit in `~/.config/systemd/user`.
- `.github/workflows/ci.yml` (fmt, clippy -D warnings, test, pnpm build, test:ui) and `release.yml` (on tag `v*`).

## Commands
- Build all bundles: `pnpm tauri build` -> `target/release/bundle/{deb,rpm,appimage}/`
  (`Display00_0.2.0_amd64.deb`, `Display00-0.2.0-1.x86_64.rpm`, `Display00_0.2.0_amd64.AppImage`).
- Release assets: the three above + `display00-<ver>-linux-x86_64.tar.gz` + `SHA256SUMS`.
- Arch: `cd packaging/arch && makepkg -si`.
- Nix: `nix run github:marioxdlolhola/Display00`; first build needs `pnpmDeps.hash` filled in (build once, copy the `got:` hash), and `nix flake lock` to create flake.lock.
- Nix with Home Manager: Hyprland config is read-only; set `programs.display00.hyprlandInclude = true`
  (appends `source = ~/.config/hypr/monitors.conf`).

## Known gaps
- No `LICENSE` file in the repo yet (PKGBUILD/tarball install it if present). Add an MIT LICENSE.
- Cargo crate versions (`Cargo.toml`, `src-tauri/Cargo.toml`) are still 0.1.0; bump to 0.2.0.
- deb/rpm bundles also ship Tauri's `libgsttauriasset.so` (media plugin, ~harmless); could be dropped with `bundleMediaFramework` only affecting AppImage.
- Local builds on Arch link against glibc 2.39; release builds on ubuntu-22.04 (glibc 2.35) are what supports Debian 12+/Ubuntu 22.04+.
