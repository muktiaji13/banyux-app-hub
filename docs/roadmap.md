# BANYUX App Hub Roadmap

- **Stage 0–7 (Completed in v0.1.0):**
  - Schema-validated curated catalog (`26` audited open-source apps across all 14 categories) + optional HTTPS static JSON catalog refresh.
  - `AptBackend` (with Ubuntu 24.04 Snap-wrapper detection & `APT::Status-Fd` progress), `FlatpakBackend` (streaming `appstream.xml.gz`, local icon resolution & explicit Flathub opt-in), and official `PacmanBackend` (anti-partial-upgrade policy).
  - Stateless zero-GTK Polkit helper (`/usr/libexec/banyux-apphub-helper`) + serialized phase-safe `OperationManager`.
  - Native GTK4 + `libadwaita v1.5` 8-view UI, `--status-json` Control Center integration contract, `.deb`, `.tar.gz`, `install.sh`, and Arch `PKGBUILD`.
- **Future Post-v0.1 Extensions:**
  - Dedicated BANYUX Control Center UI card consuming `banyux-app-hub --status-json`.
  - Optional async HTTPS screenshot thumbnail caching into `~/.cache/banyux-app-hub/screenshots/`.
  - Optional opt-in terminal-assisted `AUR (yay)` module on Arch Linux workstations and AppImage launcher management if user demand justifies them.
