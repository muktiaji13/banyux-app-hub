# BANYUX App Hub — Stage 0 Architecture, Hybrid Catalog & Security Specification

- **Project Name:** BANYUX App Hub
- **Application ID:** `org.banyux.AppHub`
- **Repository Path:** `/home/mukti/Projects/SO/banyux-app-hub` (standalone Git repository; zero commits/pushes without explicit user approval)
- **Development Host:** Arch Linux (`x86_64`, Intel Celeron N4020 2C/2T, `~7.6 GiB` RAM, `0 B` swap)
- **Primary Target OS:** BANYUX OS (Ubuntu 24.04 LTS base) & Arch Linux workstation compatibility
- **Language & GUI Stack:** Rust (`edition = "2021"`, `rust-version = "1.78"`), `gtk4` (`0.9`, `features = ["v4_10"]`), `libadwaita` (`0.7`, `features = ["v1_5"]`)
- **Backends (Selected Approach B):** `FlatpakBackend` (cross-distro) + auto-detected `AptBackend` (BANYUX OS / Ubuntu / Debian) + auto-detected `PacmanBackend` (official Arch repositories) + `Stateless Polkit Helper` (`/usr/libexec/banyux-apphub-helper`)
- **License:** `GPL-3.0-or-later` (`Copyright (C) 2026 Mukutist`)
- **Date:** 2026-12-08

> [!IMPORTANT]
> **Stage 0 Hard Gate (Builder Review: Passed):** No repository scaffolding, product code, Polkit policy installation, or package mutations are executed until this design document receives explicit user approval.

---

## 1. Intent, Sizing, Goals, Non-Goals & Anti-Goals

### 1.1 Sizing & Intent
This work is sized as a **full standalone application project** (`banyux-app-hub`).

**Why it exists:** Linux package installation on entry-level and mainstream desktops is fragmented across CLI commands (`apt`, `flatpak`, `pacman`), raw library-cluttered package lists (`60,000+` Debian packages), and heavyweight software centers (`gnome-software` + `packagekitd` consuming `250–450 MiB` of background RAM). **BANYUX App Hub** provides a modern, curated, transparent, low-memory native Linux application store frontend that owns the **user experience and editorial catalog** while keeping the OS package managers as the **single source of truth** for package availability, versions, dependencies, integrity verification, and installation state—requiring **zero private servers**, **zero mandatory cloud accounts**, and **zero permanent background daemons**.

### 1.2 Goals
1. **Curated + Dynamic Hybrid Discovery:** Ship a schema-validated local curated BANYUX catalog (`catalog/apps.json`) merged seamlessly with live local package manager metadata (`APT`, `Flatpak`, and `Pacman`), distinguishing desktop applications from CLI tools, libraries, fonts, drivers, and runtimes.
2. **Transparent Multi-Source Selection:** Clearly show every available source for an application (e.g., `APT` vs `Flatpak`, or `Pacman` vs `Flatpak`) with real package ID, version, repository/remote name, and install state—defaulting to official OS native packages first (except Ubuntu transitional Snap-wrapper dummy `.deb` packages) and trusted Flatpak remotes second.
3. **Zero-Daemon Privileged Security:** Run the entire GTK4/libadwaita UI strictly as an unprivileged desktop user (`geteuid() != 0`), performing privileged `APT` and `Pacman` mutations through a tiny, stateless, shell-free Rust Polkit helper (`/usr/libexec/banyux-apphub-helper`) and `Flatpak` transactions through Flatpak's native CLI/Polkit mechanism.
4. **Responsive, Honest Operation Queue:** Run all package queries and mutations off the GTK main thread via a serialized `OperationManager` that reports real progress percentages only when emitted by the backend (`APT::Status-Fd`, Flatpak OSTree progress, Pacman progress) and indeterminate progress otherwise, with safe phase-gated cancellation.
5. **Offline-First Resilience:** Launch cleanly with zero network connectivity using the bundled catalog and local disk caches (`~/.cache/banyux-app-hub/`), clearly marking unverified/offline repository states instead of pretending offline catalog entries are installable.
6. **Celeron N4020 Resource Discipline:** Maintain `0` background daemons when closed, `0` periodic background polling timers when idle, bounded widget rendering (paginated search results), and streaming gzip/XML/tar parsers so metadata indexing stays fast and low-memory.

### 1.3 Non-Goals (MVP)
- Hosting or operating any BANYUX package mirror, custom binary repository, or paid store account system.
- AUR / `yay` community PKGBUILD compilation (explicitly excluded when user selected **Approach B**; trait boundary leaves room for future backends).
- Snap (`snapd`) or AppImage management in MVP (trait boundary remains extensible).
- Automatic silent background updates or system tray resident update-notifier daemons.
- Modifying `banyux-control-center` source code in-place during MVP; instead, `banyux-app-hub` exposes a clean `--status-json` / `--doctor` CLI & config contract for Stage 7 Control Center integration.

### 1.4 Anti-Goals (Hard Failures Even If Technically Functional)
- Running `banyux-app-hub` GUI as `root` (`geteuid() == 0` must immediately refuse and exit non-zero).
- Constructing shell command strings (`sh -c`, `bash -c`) or interpolating catalog/user strings into commands.
- Modifying `/var/lib/dpkg`, `/var/lib/pacman`, or `/var/lib/flatpak` databases directly instead of delegating to `apt-get`, `pacman`, and `flatpak`.
- Silently adding Flathub or any third-party repository without explicit user explanation and opt-in confirmation.
- Running `apt` on Arch Linux or `pacman` on Ubuntu/BANYUX OS.
- Running partial-upgrade `pacman -Sy <pkg>` on Arch Linux, or running forced cascade/autoremove (`apt-get autoremove`, `dpkg --force-*`, `pacman -Rdd`, `pacman -Rns`) without explicit user consent.
- Displaying a `"Verified"` badge merely because a package exists in a repository, inventing compatibility claims, or displaying fake progress numbers (e.g., hardcoded `50%` / `75%`).

---

## 2. Stage 0 Audited Environment & Constraints

Audited empirically on the development workstation (`2026-12-08`):

| Layer | Audited Development Host (Arch Linux) | Primary Production Target (BANYUX OS / Ubuntu 24.04 LTS) |
|---|---|---|
| **Hardware Baseline** | Intel Celeron N4020 (2C/2T), `7.57 GiB` RAM, **`0 B` swap** (`CARGO_BUILD_JOBS=1` required during builds) | Entry-level `x86_64` (`4–8 GiB` RAM) & mainstream desktops |
| **Rust Toolchain** | `rustc 1.99.1`, `cargo 1.99.1`, `clippy 0.1.99`, `rustfmt 1.10.0` | `rustc >= 1.78` |
| **GTK4 / libadwaita** | `gtk4 4.24.2`, `libadwaita-1 1.10.0`, `glib-2.0 2.90.2` | `libgtk-4-1 (>= 4.14)`, `libadwaita-1-0 (>= 1.5.0)` — **C API features capped strictly at `gtk4 v4_10` and `libadwaita v1_5`** |
| **Available Backends** | `flatpak 1.18.6` (`flathub` user+system, `/var/lib/flatpak/appstream/.../appstream.xml.gz`), `pacman` (`/var/lib/pacman/sync/*.db` gzip tarballs + `/var/lib/pacman/local/`) | `apt-get` / `apt-cache` / `dpkg-query` (`/var/lib/apt/lists/*_Packages*`, `/var/lib/dpkg/status`), `flatpak` |
| **Privilege Layer** | `/usr/bin/pkexec`, `/usr/lib/polkit-1/polkitd` (`pkcon` / PackageKit absent) | `/usr/bin/pkexec`, `polkitd` (`policykit-1` / `polkitd`) |
| **Headless UI Testing** | `xvfb-run` (`-s "-noreset ..."`), `dbus-run-session` | Ubuntu 24.04 CI (`xvfb-run -a -s "-noreset -screen 0 1280x800x24"`) |

### 2.1 Critical Ubuntu 24.04 LTS Finding: Transitional Snap-Wrapper `.deb` Packages
On Ubuntu 24.04 LTS, certain canonical desktop package names in APT (`firefox`, `thunderbird`, `chromium-browser`) are empty transitional `.deb` wrappers (`Depends: snapd` / `Pre-Depends: snapd`, description containing `"Transitional package"` / `"snap"`) whose `preinst` script installs `snapd` and pulls a Snap behind the user's back.
- **Design Rule:** `AptBackend` inspects `Depends`, `Pre-Depends`, `Section`, and `Description` metadata. Any package matching a `snapd` transitional wrapper is tagged `OriginNote::UbuntuSnapTransition`.
- It is **never** hidden dishonestly if searched directly, **never** silently executed without a clear warning dialog (*"This Ubuntu APT package is a transitional wrapper that installs snapd and the Snap version"*), and when an app also has a real `Flatpak` source (or a real non-transitional `.deb` from Mozilla/BANYUX repo), default source priority automatically prefers the real **Flatpak** (or real native `.deb`) over the dummy Snap wrapper.

---

## 3. Architectural Approaches Evaluated & User Decision

### Approach A (Rejected) — Flatpak-Only Store
- **Summary:** Support only `FlatpakBackend` via Flathub without native OS package managers or a Polkit helper.
- **Trade-offs:** Simplest codebase and identical cross-distro behavior, **but** cannot install or update lightweight native OS utilities, CLI tools, fonts, drivers, or `banyux-*` packages, and incurs `600 MB–1 GB` initial Flatpak runtime downloads on storage-constrained laptops.

### Approach B (Selected by User) — Hybrid `Flatpak` + Auto-Detected `APT` (Ubuntu/BANYUX OS) + Official `Pacman` (Arch Linux) via Stateless Polkit Helper
- **Summary:** Combine `FlatpakBackend` across all Linux hosts with automatic runtime detection of the host's official native package manager: `AptBackend` on Debian/Ubuntu/BANYUX OS and `PacmanBackend` (official GPG-signed sync repositories only) on Arch Linux. All privileged native package mutations run through a single, tiny, stateless, shell-free Rust helper (`/usr/libexec/banyux-apphub-helper`) authorized via PolicyKit (`org.banyux.AppHub.policy`).
- **Why chosen:** Delivers a genuine, full-featured OS application store on **BANYUX OS (`APT + Flatpak`)** while also functioning 100% live with real installs/removals/updates on the **Arch Linux development host (`Pacman + Flatpak`)** today, with `0 MB` idle daemon overhead and 100% GPG-verified binary package integrity.

### Approach C (Deferred) — Approach B + Opt-In Terminal-Assisted `yay` / AUR Module
- **Summary:** Adds an optional `AurBackend` on Arch Linux that searches AUR metadata and spawns an unprivileged terminal window running `yay -S -- <pkg>` (because `makepkg` forbids running as `root` under `pkexec` and requires manual `PKGBUILD` review).
- **Why deferred:** Keeps v0.1 security boundaries uniform (100% GPG-verified repository binaries inside the in-app `OperationManager` queue) while `PackageBackend` remains clean enough to plug in an external/terminal backend later if desired.

---

## 4. System Architecture & Binary Separation

```mermaid
flowchart LR
    subgraph UserSpace["Unprivileged User Space (geteuid != 0)"]
        UI["GTK4 + libadwaita UI\n(Home, Search, Categories, Details,\nInstalled, Updates, Queue, Settings)"]
        OM["OperationManager\n(Single Serialized Worker Thread\n+ Progress/Cancel Channels)"]
        CAT["Hybrid Catalog & Search Engine\n(Curated apps.json + Local Disk Cache)"]
        APT_R["AptBackend (Read-Only)\n/var/lib/apt/lists + /var/lib/dpkg/status\n+ AppStream / .desktop"]
        FP["FlatpakBackend\nappstream.xml.gz + flatpak CLI"]
        PAC_R["PacmanBackend (Read-Only)\n/var/lib/pacman/sync/*.db\n+ /var/lib/pacman/local/"]
    end

    subgraph PrivSpace["Stateless Privileged Helper (pkexec / Polkit)"]
        HELPER["/usr/libexec/banyux-apphub-helper\n(Strict argv validator, zero shell,\nJSONL progress emitter, exits immediately)"]
        APT_W["apt-get (APT::Status-Fd)"]
        PAC_W["pacman (-S / -R / -Syu --noconfirm)"]
    end

    UI <-->|"mpsc commands /\nglib::MainContext updates"| OM
    UI --> CAT
    CAT --> APT_R
    CAT --> FP
    CAT --> PAC_R
    OM --> FP
    OM -->|"pkexec argv"| HELPER
    HELPER --> APT_W
    HELPER --> PAC_W
```

### 4.1 Cargo Workspace & Justified Dependencies
Single Cargo workspace with two binary targets (`banyux-app-hub` and `banyux-apphub-helper`) plus library module tree `banyux_app_hub`:
- **`gtk4` (`0.9`, `features = ["v4_10"]`)** & **`libadwaita` (`0.7`, `features = ["v1_5"]`)** — *GUI binary only*; native Linux UI widgets, `AdwApplication`, `AdwToastOverlay`, `AdwStatusPage`, `AdwPreferencesGroup`, and responsive layout. (`banyux-apphub-helper` does **not** link GTK4/libadwaita so the privileged binary has a minimal attack surface and tiny footprint!)
- **`serde` (`1.0`, `derive`)**, **`serde_json` (`1.0`)**, **`toml` (`0.8`)** — strict schema parsing for `catalog/apps.json`, helper JSONL progress IPC, cache files, and `settings.toml`.
- **`flate2` (`1.0`)**, **`tar` (`0.4`)**, **`quick-xml` (`0.37` or latest cached-compatible)** — streaming zero-DOM decompression and parsing of Flatpak `appstream.xml.gz`, APT `Packages.gz` / DEP-11 AppStream XML, and Pacman `core.db`/`extra.db` `.tar.gz` sync databases in `< 15 MiB` working RAM.
- **`sha2` (`0.10`)** — SHA-256 verification for optional static catalog updates and screenshot cache keys.
- **`libc` (`0.2`)** — `geteuid()`, `O_NOFOLLOW` symlink-safe config/cache file operations, and process group/signal management (`kill`).

*(Builder Call: Instead of pulling in `tokio` + `reqwest` + `openssl` (`120+` extra crates), background operations run on dedicated `std::thread` workers communicating with GTK via `std::sync::mpsc` / `glib::MainContext::channel` or `glib::idle_add_local`, and optional HTTPS fetches for user-configured public catalog JSON or lazy App Details screenshots invoke `/usr/bin/curl` with strict `argv` (`--proto =https --tlsv1.2 -fsSL --max-filesize ... --connect-timeout 5 --max-time 15 -- <validated_https_url>`) only when online and explicitly needed.)*

---

## 5. Curated BANYUX App Catalog & Optional Public Update

### 5.1 Bundled Local Catalog (`catalog/apps.json`)
Compiled-in fallback (`include_str!("../catalog/apps.json")`) AND installed to `/usr/share/banyux-app-hub/catalog/apps.json` so the store works 100% offline even on a fresh install.

```json
{
  "schema_version": 1,
  "catalog_version": "2026.12.1",
  "apps": [
    {
      "id": "org.videolan.VLC",
      "name": "VLC Media Player",
      "summary": " versatile open-source multimedia player",
      "description": "Plays most multimedia files as well as DVDs, Audio CDs, VCDs, and network streaming protocols without external codec packs.",
      "developer": "VideoLAN",
      "categories": ["Multimedia"],
      "icon": "vlc",
      "screenshots": [],
      "homepage": "https://www.videolan.org/vlc/",
      "license": "GPL-2.0-or-later",
      "featured": true,
      "recommended": true,
      "verified_metadata": true,
      "compatibility_notes": "Requires X11 or Wayland desktop session",
      "sources": [
        {
          "backend": "apt",
          "package_id": "vlc"
        },
        {
          "backend": "pacman",
          "package_id": "vlc"
        },
        {
          "backend": "flatpak",
          "package_id": "org.videolan.VLC",
          "remote": "flathub"
        }
      ]
    }
  ]
}
```

### 5.2 Strict Catalog Validation Rules (`src/catalog/validation.rs`)
1. `schema_version` must equal `1` (unknown schema versions return `AppHubError::UnsupportedCatalogSchema` and fall back safely to the bundled catalog).
2. `id` must be unique across `apps`, ASCII `[A-Za-z0-9._-]`, `3..=128` chars, no leading/trailing `.` or `-`.
3. `name` (`1..=80` chars), `summary` (`1..=160` chars), and `description` (`1..=4000` chars) must be non-empty and stripped of ASCII control characters (except `\n` in `description`).
4. `categories` must contain `1..=4` entries drawn exclusively from the **14 canonical categories**:
   `Internet`, `Browser`, `Communication`, `Multimedia`, `Graphics`, `Office`, `Development`, `Education`, `Games`, `System Tools`, `Utilities`, `Security`, `File Management`, `Productivity`.
5. `homepage` (if present) and every entry in `screenshots` must parse as a strict `https://` URL (`<= 512` chars, zero whitespace/control chars, no `file://`, `javascript:`, or local paths).
6. Each entry in `sources` (`1..=6` items) must specify a known `backend` (`apt`, `flatpak`, `pacman`) and pass that backend's strict `validate_package_id()` validator.
7. **Honest Availability & `verified_metadata`:**
   - `verified_metadata: true` is permitted **only** on curated catalog items whose package IDs were audited against Ubuntu 24.04 (`noble`) / Flathub / Arch `extra`. Dynamic repository-only packages **never** receive `verified_metadata = true`.
   - A catalog source entry is marked **`Available`** in the UI **only** after the active local `PackageBackend` confirms that `package_id` exists in the host's configured repositories/remotes (or is currently installed). If the host is offline with an empty repo cache, or the repo/remote is not enabled (e.g., `universe` disabled or `flathub` not added), the source displays **`Unavailable in current repositories`** / **`Requires Flathub remote`** and the Install button is gated accordingly.
8. **Initial Production Curated Catalog (`~24` real audited apps across all 14 categories):**
   Every entry in `catalog/apps.json` will be a real, well-known open-source Linux application with verified Ubuntu 24.04 `main`/`universe`, Arch `core`/`extra`, and Flathub IDs (e.g., Firefox, Chromium, Thunderbird, Signal/Telegram/Pidgin, VLC, MPV, Audacity, Kdenlive, OBS Studio, GIMP, Inkscape, Blender, Krita, LibreOffice, Geany, KeePassXC, qBittorrent, Transmission, Remmina, FileZilla, Flameshot, GParted, Thunar/Nautilus/Dolphin, GCompris/Stellarium, SuperTuxKart/0 A.D., Neovim/btop). No invented or placeholder apps.

### 5.3 Optional Public Static Catalog Update
- **Default:** Disabled (`custom_catalog_url = ""` in `~/.config/banyux-app-hub/settings.toml`). Zero network requests on startup.
- **When User Configures an HTTPS Static JSON URL:** Manual *"Refresh Catalog"* button fetches the JSON (`<= 2 MiB`, `https://` only), runs the full `validate_catalog()` check, writes atomically to `~/.cache/banyux-app-hub/remote_catalog_v1.json`, and falls back seamlessly to the bundled catalog with a non-blocking warning toast if validation or network fails. Catalog JSON **cannot** specify executable URLs, shell scripts, or custom repository URLs to auto-add.

---

## 6. Modular Package Backend Design & Strict Input Validation

### 6.1 Package Identifier Validation (`src/security/validation.rs`)
Every `package_id` and `remote` is validated **both** in the unprivileged UI/OperationManager **and** independently inside `banyux-apphub-helper` before constructing `Command::new(...)`:
- **Never begins with `-`** (blocks option injection even alongside `--`).
- **APT Package ID:** `^[a-z0-9][a-z0-9+.-]{0,127}$` (Debian Policy §5.6.1; optional architecture suffix `:amd64` / `:all` rejected unless explicitly matched against `[a-z0-9]+`, default bare package name).
- **Pacman Package ID:** `^[a-z0-9@._+][a-z0-9@._+-]{0,127}$` (no `/`, no `:`, no spaces, no leading `-` or `.`, blocks `pacman -U /path/to/file` local tarball spoofing).
- **Flatpak App ID:** Reverse-DNS `^[A-Za-z_][A-Za-z0-9_-]*(\.[A-Za-z_][A-Za-z0-9_-]*){2,}$` (`<= 255` chars, at least 3 dot-separated segments, e.g. `org.mozilla.firefox`).
- **Flatpak Remote Name:** `^[A-Za-z0-9][A-Za-z0-9._-]{0,63}$`.

### 6.2 Backend Trait (`src/package/backend.rs`)
```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum BackendKind {
    Apt,
    Flatpak,
    Pacman,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PackageKind {
    DesktopApp,
    CliTool,
    Library,
    Development,
    Font,
    Plugin,
    Driver,
    Runtime,
    SystemPackage,
}

pub trait PackageBackend: Send + Sync {
    fn kind(&self) -> BackendKind;
    fn is_available(&self) -> bool;
    fn status_summary(&self) -> BackendStatus;

    /// Loads or refreshes the in-memory repository & installed index from local OS state.
    fn load_index(&self) -> Result<BackendIndex, AppHubError>;

    fn list_installed(&self) -> Result<Vec<PackageRecord>, AppHubError>;
    fn list_updates(&self) -> Result<Vec<PackageUpdate>, AppHubError>;
    fn get_details(&self, package_id: &str) -> Result<Option<PackageDetails>, AppHubError>;

    /// Executes a mutating operation synchronously on the dedicated OperationManager worker thread,
    /// streaming real progress events and honoring cooperative cancellation where safe.
    fn execute_mutation(
        &self,
        op: BackendMutation,
        cancel: &CancelToken,
        progress: &mut dyn FnMut(ProgressUpdate),
    ) -> Result<MutationOutcome, AppHubError>;
}
```
*(Builder Call: Using a synchronous worker-thread trait with `&CancelToken` and `progress` callback instead of `async_trait` + `tokio` keeps dependencies minimal, eliminates lifetime/Send friction with GTK4 RC pointers, and maps 1-to-1 onto serialized subprocess pipe streaming.)*

### 6.3 Backend Implementations & Desktop-vs-Library Classification

#### A. `AptBackend` (`src/package/apt.rs`)
- **Host Guard:** Active on hosts where `/etc/debian_version`, `/usr/bin/apt-get`, and `/usr/bin/dpkg-query` exist (plus injectable `Sysroot` constructor so 100% of APT indexing, Debian `dpkg` version comparison, Snap-wrapper detection, `APT::Status-Fd` progress parsing, and mock helper execution run in automated tests on Arch Linux!).
- **Read-Only Indexing:**
  - Streams `/var/lib/dpkg/status` for exact installed status & installed versions (`Status: install ok installed`).
  - Streams `/var/lib/apt/lists/*_Packages` / `*_Packages.gz` (and falls back to `apt-cache` if compressed with zstd/lz4 via `apt-helper cat-file` when on Ubuntu) extracting `Package`, `Version`, `Section`, `Installed-Size`, `Maintainer`, `Homepage`, `Depends`, `Pre-Depends`, and `Description`, plus repository origin from the list filename (`ubuntu-noble-main`, `ubuntu-noble-universe`, `banyux-main`, etc.).
  - Cross-references `/usr/share/applications/*.desktop` and DEP-11 AppStream metadata (`/var/lib/swcatalog/yaml/*.yml.gz` or `/var/lib/apt/lists/*Components*.yml.gz` if present) to classify `PackageKind`:
    - `Section` in `libs`/`oldlibs` or `lib*` without `.desktop` -> `Library`
    - `Section` in `libdevel`/`devel` (`*-dev`) -> `Development`
    - `Section` `fonts` (`fonts-*`) -> `Font`
    - `Section` `kernel` / `*-dkms` / `*-driver*` -> `Driver`
    - Owns `.desktop` (`Type=Application`, not `NoDisplay=true`), matches AppStream `desktop-application`, or matches curated catalog desktop entry -> `DesktopApp`
    - `Section` `utils`/`admin`/`net`/`editors`/`shells` executable without `.desktop` -> `CliTool` / `SystemPackage`.
- **Privileged Execution via `banyux-apphub-helper`:**
  - `refresh`: `apt-get update -o APT::Status-Fd=3`
  - `install`: `apt-get install -y -o Dpkg::Use-Pty=0 -o APT::Status-Fd=3 -- <package_id>` (with `DEBIAN_FRONTEND=noninteractive`)
  - `remove`: `apt-get remove -y -o Dpkg::Use-Pty=0 -o APT::Status-Fd=3 -- <package_id>` (never `--purge`, never `autoremove`, never `--allow-remove-essential`!)
  - `update`: `apt-get install --only-upgrade -y -o Dpkg::Use-Pty=0 -o APT::Status-Fd=3 -- <package_id>` (or `apt-get upgrade -y` for Update All, never `full-upgrade`/`dist-upgrade` that removes packages silently).
  - Parses `dlstatus:<id>:<pct>:<msg>` (`Downloading`, exact `%`) and `pmstatus:<pkg>:<pct>:<msg>` (`Installing`/`Removing`/`Updating`, exact `%`, disabling cancellation once `pmstatus` begins!).

#### B. `FlatpakBackend` (`src/package/flatpak.rs`)
- **Host Guard:** Active when `/usr/bin/flatpak` exists.
- **Remotes & Zero-Silent-Config Policy:**
  - Queries `flatpak remotes --system --columns=name,title,url,options` and `flatpak remotes --user --columns=name,title,url,options`.
  - If no remotes exist (or `flathub` is missing when viewing a Flathub curated app), UI displays an informative card explaining Flathub (`https://flathub.org`) and an explicit **"Configure Flathub…"** dialog letting the user choose **Per-User (`--user`, no root password)** or **System-Wide (`--system`, Polkit prompt)** before invoking `flatpak remote-add --if-not-exists flathub https://dl.flathub.org/repo/flathub.flatpakrepo`.
- **Read-Only Offline-Cached Indexing:**
  - Streams `/var/lib/flatpak/appstream/<remote>/<arch>/active/appstream.xml(.gz)` and `~/.local/share/flatpak/appstream/<remote>/<arch>/active/appstream.xml(.gz)` with `quick-xml`, extracting default-locale `<component type="desktop-application">` metadata (`id`, `name`, `summary`, `description`, `project_license`, `developer`, `categories`, `url`, `screenshots`, latest `<release version="...">`, and local cached icon path under `.../active/icons/{128x128,64x64}/<id>.png`).
  - Persists a compact parsed digest in `~/.cache/banyux-app-hub/flatpak_index_v1.json` keyed by `(path, mtime, size)` so subsequent startups load `2,500+` Flathub apps in `< 40 ms` with **zero network queries**.
  - Overlays live truth from `flatpak list --columns=application,name,version,branch,origin,installation,options` (`--app` -> `DesktopApp`, `--runtime` -> `Runtime`).
  - Queries updates via `flatpak remote-ls --updates --columns=application,name,version,branch,origin` (only when user opens Updates / clicks Check Updates, returning clean offline status if network is down).
- **Execution:**
  - Runs `flatpak install/uninstall/update --noninteractive --assumeyes [--user|--system] <remote> <app_id>` (or `<app_id>` for uninstall/update) directly as the desktop user (Flatpak natively negotiates Polkit D-Bus auth for `--system` without wrapping in `pkexec`). Parses emitted `%` progress lines when present, falling back to `Indeterminate`.

#### C. `PacmanBackend` (`src/package/pacman.rs`)
- **Host Guard:** Active on hosts where `/etc/arch-release` and `/usr/bin/pacman` exist (plus injectable `Sysroot` for hermetic unit tests). Never runs on Ubuntu/BANYUX OS.
- **Read-Only Indexing:**
  - Streams `/var/lib/pacman/local/<pkg>-<ver>/{desc,files}` to map installed packages, versions, descriptions, licenses, sizes, reverse dependencies, and whether `files` contains `usr/share/applications/*.desktop` (`DesktopApp` vs `Library`/`CliTool`/`Font`).
  - Streams `/var/lib/pacman/sync/*.db` (`.tar.gz` archives: `core.db`, `extra.db`, `multilib.db`, etc.) to index all available official repository packages in-memory/cache (`~/.cache/banyux-app-hub/pacman_index_v1.json` keyed by sync DB `(mtime, size)`).
  - Computes available updates without root by comparing `local` versions against `sync` DB versions using Arch `vercmp` algorithm (and supports `checkupdates` when user explicitly clicks *Refresh Updates* online).
- **Safe Arch Transaction Policy via `banyux-apphub-helper`:**
  - **Install:** `pacman -S --noconfirm --needed -- <repo>/<package_id>` (or `<package_id>`). **Never** runs `pacman -Sy <pkg>` (prevents Arch partial-upgrade breakage!). If local sync DB mirrors return `404` (stale sync DB, just like the user experienced earlier with `tailscale`!), App Hub detects the 404 output and suggests running **System Update (`Sync & Upgrade All`)** first.
  - **Remove:** `pacman -R --noconfirm -- <package_id>` (safe non-cascading removal; if other installed packages depend on it, `pacman -R` exits cleanly with the exact dependency list, which App Hub displays to the user instead of force-breaking dependencies!).
  - **Update:** On Arch Linux, updating individual libraries in isolation causes partial upgrades; therefore `Pacman` updates execute as an atomic **`Sync & Upgrade System Packages` (`pacman -Syu --noconfirm`)** action with explicit user confirmation showing all packages to be upgraded.

---

## 7. Stateless Polkit Helper & Security Architecture

### 7.1 PolicyKit Definition (`packaging/polkit/org.banyux.AppHub.policy`)
- Action ID: `org.banyux.AppHub.manage-packages`
- `<allow_any>auth_admin</allow_any>`, `<allow_inactive>auth_admin</allow_inactive>`, `<allow_active>auth_admin_keep</allow_active>`
- `org.freedesktop.policykit.exec.path`: `/usr/libexec/banyux-apphub-helper`
- `org.freedesktop.policykit.exec.allow_gui`: `false`

### 7.2 Helper Hardening (`src/bin/banyux-apphub-helper.rs`)
1. Sanitizes environment on entry (`clearenv`-equivalent: retains only safe `PATH=/usr/sbin:/usr/bin:/sbin:/bin`, `LC_ALL=C.UTF-8`, `LANG=C.UTF-8`, `DEBIAN_FRONTEND=noninteractive`).
2. Accepts strictly enumerated subcommands:
   - `apt-refresh`
   - `apt-install <pkg_id>`
   - `apt-remove <pkg_id>`
   - `apt-upgrade-one <pkg_id>`
   - `apt-upgrade-all`
   - `pacman-install <pkg_id>`
   - `pacman-remove <pkg_id>`
   - `pacman-sync-upgrade`
3. Re-verifies host OS guard (`/etc/debian_version` for `apt-*`, `/etc/arch-release` for `pacman-*`) and re-runs `validate_package_id()` inside the root helper before calling `Command::new("/usr/bin/apt-get")` or `Command::new("/usr/bin/pacman")`.
4. Emits single-line JSON progress records (`{"event":"phase","phase":"downloading","percent":42.5,"detail":"..."}`) to stdout so `OperationManager` parses structured state transitions without fragile locale-dependent regexes.

---

## 8. Hybrid Merger, Source Priority & Search Engine

1. **Entity Deduplication:**
   - Curated `CatalogApp` entries define canonical `AppEntry` records and bind their listed `sources` (`apt`, `flatpak`, `pacman`) to live `BackendIndex` records.
   - Unmapped `DesktopApp` entries from `Flatpak` (AppStream ID) and `APT`/`Pacman` (matched by normalized `.desktop` AppStream ID or package name) are merged so e.g. `org.gimp.GIMP` (Flatpak) and `gimp` (APT/Pacman) appear as **one unified application card** with a multi-source badge (`APT · Flatpak` or `Pacman · Flatpak`), while keeping each source selectable in App Details!
2. **Default Source Priority:**
   1. Official native OS repository (`APT` on BANYUX/Ubuntu, `Pacman` on Arch) — **unless** the APT package is flagged `UbuntuSnapTransition`, in which case a verified `Flatpak` source takes priority.
   2. Configured trusted Flatpak remote (`flathub`).
   3. Other configured remotes or transitional wrappers (never auto-selected silently).
   *(Users can flip preferred default between `Official OS Package First` and `Flatpak First` in Settings.)*
3. **7-Tier Deterministic Ranking (`src/search/ranking.rs`):**
   1. Exact display name match (case-insensitive)
   2. Exact Application ID match (`org.mozilla.firefox`)
   3. Exact Package ID match (`firefox`, `neovim`)
   4. Curated catalog match (`featured` / `recommended` tie-breaker)
   5. Prefix / word-boundary application name match
   6. Summary / Category / Developer match
   7. Description / secondary repository package match
4. **Performance Guardrails:** `150 ms` input debounce on `GtkSearchEntry`; searches run purely against in-memory pre-normalized lowercase tokens (`< 5 ms` for `5,000` desktop apps, `< 25 ms` across `70,000` full repo packages); UI renders the top `50` cards initially with a *"Show More Results"* button.

---

## 9. GTK4 + libadwaita UI Design (`v1.5`-Compatible + BANYUX Stitch Palette)

```
┌──────────────────────────────────────────────────────────────────────────────────┐
│ ● ● ●   BANYUX App Hub                        [ 🔍 Search apps & packages... ] ⟳ │
├────────────────────┬─────────────────────────────────────────────────────────────┤
│ 🏠 Home            │  [⚠ 3 Updates Available — View Updates]                     │
│ 🔍 Search          │                                                             │
│ 🗂 Categories      │  FEATURED FOR BANYUX OS                                     │
│ 📦 Installed (42)  │  ┌──────────────────────┐ ┌──────────────────────┐          │
│ ⬆ Updates (3)      │  │ [Icon] Firefox       │ │ [Icon] VLC Player    │          │
│ ⏳ Queue (1)       │  │ Web Browser   ✓ Verif│ │ Multimedia   ✓ Verif │          │
│ ⚙ Settings         │  │ [Flatpak · Pacman]   │ │ [Pacman · Flatpak]   │          │
│                    │  └──────────────────────┘ └──────────────────────┘          │
│ ─────────────────  │                                                             │
│ Active Backends:   │  CATEGORIES                                                 │
│  ● Pacman (Arch)   │  [Internet] [Browser] [Multimedia] [Graphics] [Development] │
│  ● Flatpak         │  [Office] [System Tools] [Utilities] [Security] [Games] ... │
└────────────────────┴─────────────────────────────────────────────────────────────┘
```

- **8 Views:** `Home`, `Search`, `Categories` (all 14 canonical categories with non-empty counts & informative empty states), `App Details` (with source dropdown, `Verified Metadata` badge explanation tooltip, lazy screenshots, honest `Unknown` fallback for missing fields, and Install/Remove/Update actions), `Installed Apps` (desktop-filtered by default + toggle for CLI/system packages, source filter, sort), `Updates` (honest backend diff + safe update policy), `Queue` (live status across the 10 `OperationStatus` states, real or indeterminate `GtkProgressBar`, expandable terminal output log, phase-safe Cancel button), and `Settings` (backend health, explicit Flathub opt-in dialog, source preference, optional static catalog URL, cache management, theme switcher).
- **Confirmation Dialogs:** Shown before any privileged operation, large runtime pull, package removal (displaying package ID, source, and reverse dependencies), or Arch `pacman -Syu` sync-upgrade.

---

## 10. Cache, Offline Semantics, Resource Budgets & Packaging

### 10.1 XDG Directories & Atomic Persistence
- **Config:** `~/.config/banyux-app-hub/settings.toml` (`O_NOFOLLOW`, `0600` file / `0700` dir, `.tmp` + `fdatasync` + `rename`, corrupt file backed up to `settings.toml.bak` with toast notice).
- **Cache:** `~/.cache/banyux-app-hub/` (`flatpak_index_v1.json`, `apt_index_v1.json`, `pacman_index_v1.json`, `remote_catalog_v1.json`, `recent_ops_v1.json`, `screenshots/`). Every cache file carries `schema_version = 1`, `created_unix_secs`, and source `(mtime, size)` fingerprint. Corrupt JSON is discarded and rebuilt cleanly; package managers always remain the source of truth for install/version status.

### 10.2 Offline Behavior
- UI opens immediately offline with zero errors.
- Bundled `catalog/apps.json` + local disk metadata caches (`appstream.xml.gz`, `/var/lib/pacman`, `/var/lib/apt/lists`) remain browsable and searchable.
- If a catalog entry has no confirmed local repository/remote metadata, its detail view explicitly shows **`Repository metadata unavailable (Offline or remote not configured)`** and disables *Install* rather than failing mysteriously mid-transaction.
- Attempting *Install* / *Update* while disconnected surfaces a clear network failure classification (`NetworkUnreachable` / `MirrorDownloadFailed`) in the Queue card.

### 10.3 Empirical Measurement Targets (To Be Measured, Never Assumed)
Stage 6 benchmarks will measure and report real values on this Celeron N4020 host:
- Cold startup to first GTK4 window map (`ms`)
- Idle RSS & private anonymous heap (`VmRSS` / `RssAnon` in `MiB`, `0` recurring idle timers)
- Curated catalog load + validation latency (`ms`)
- Local Flatpak + Pacman index load latency (`ms`) and search latency (`us` / `ms`)
- UI main-thread frame responsiveness while a background `OperationManager` job streams progress.

### 10.4 Packaging & BANYUX Control Center Integration Contract (Stage 7)
- **Packaging:** `packaging/arch/PKGBUILD` (Arch dev/test), `packaging/debian/` + `scripts/build-deb.sh` + `scripts/build-release-assets.sh` (Ubuntu 24.04 / BANYUX OS `.deb`, `.tar.gz`, `install.sh`, `SHA256SUMS`), `packaging/polkit/org.banyux.AppHub.policy`, `data/org.banyux.AppHub.desktop`, and `hicolor` SVG + PNG (`16x16`..`512x512`) icons.
- **Control Center Contract:** `banyux-app-hub --status-json` prints read-only JSON (`installed: true`, `version`, `backends: [...]`, `flathub_configured`, `default_source_policy`, `update_check_policy`) and `banyux-app-hub --open-page <updates|settings|installed>` opens directly to the requested view when launched from BANYUX Control Center.

---

## 11. What Is Left to the Builder (Explicit Builder Calls)

1. Exact internal module breakdown inside `src/` (avoiding empty boilerplate files while keeping `catalog`, `package/{backend,apt,flatpak,pacman,operation,manager}`, `search`, `security`, `config`, and `ui` cleanly separated).
2. Exact selection of the `~24` real open-source applications in `catalog/apps.json`, provided every single package ID is verified against real Ubuntu 24.04 (`noble`), Arch (`core`/`extra`), and Flathub package names and covers all 14 categories.
3. Exact CSS spacing, typography, and `libadwaita v1.5` widget composition matching BANYUX Stitch (`#0B1220` / `#111827` / `#38BDF8`).
4. Exact JSONL field names between `banyux-app-hub` and `banyux-apphub-helper`, provided all inputs are re-validated in the helper and zero shell execution is possible.
