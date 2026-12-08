# Package Manager Backends

Every backend implements `PackageBackend` (`src/package/backend.rs`) and treats the underlying OS package manager as the sole source of truth.

## 1. `AptBackend` (BANYUX OS / Ubuntu / Debian)
- Enabled only when `/etc/debian_version`, `/usr/bin/apt-get`, and `/usr/bin/dpkg-query` exist.
- Streams `/var/lib/dpkg/status` and `/var/lib/apt/lists/*_Packages(.gz)` plus `/usr/share/applications/*.desktop` to classify `DesktopApp` vs `CliTool`, `Library`, `Development`, `Font`, and `Driver`.
- **Ubuntu Snap-Wrapper Detection:** Packages depending on `snapd` or marked `"Transitional package ... snap"` receive `OriginNote::UbuntuSnapTransition` so real Flatpak sources win default priority and users see an explicit disclosure banner.
- Privileged mutations stream real percentages via `-o APT::Status-Fd=1` (`dlstatus:` / `pmstatus:`).

## 2. `FlatpakBackend` (Cross-Distro Desktop Apps)
- Enabled when `/usr/bin/flatpak` exists.
- Streams `/var/lib/flatpak/appstream/<remote>/<arch>/active/appstream.xml(.gz)` and `~/.local/share/flatpak/appstream/...` with `quick-xml`, skipping non-default `xml:lang` blocks and resolving local cached `64x64`/`128x128` icons.
- Never silently adds `flathub`; missing Flathub triggers `AppHubError::RequiresFlathubRemote` and an explicit user-consent setup action in Settings.

## 3. `PacmanBackend` (Arch Linux Development & Workstation Host)
- Enabled only when `/etc/arch-release` and `/usr/bin/pacman` exist.
- Streams `/var/lib/pacman/local/*/desc`+`files` and `/var/lib/pacman/sync/*.db` (`.tar.gz`).
- Prevents Arch partial-upgrade breakage: installs use `pacman -S --noconfirm --needed -- <pkg>` (never `-Sy`), removals use non-cascading `pacman -R --noconfirm -- <pkg>` (never `-Rdd`/`-Rns`), and updates execute full `pacman -Syu --noconfirm`.
