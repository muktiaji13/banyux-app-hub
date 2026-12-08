# BANYUX App Hub (`org.banyux.AppHub`)

Native, lightweight **Rust + GTK4/libadwaita** Linux Application Store & Package Manager Frontend (`v0.1.0`) for **BANYUX OS** (Ubuntu 24.04 LTS base) and **Arch Linux** workstations—uniting BANYUX's verified curated catalog (`catalog/apps.json`) with live **APT**, **Flatpak**, and official **Pacman** repositories while keeping the OS package managers as the sole source of truth (`0` private servers, `0` background daemons).

---

# ⚠️ REQUIREMENTS (WAJIB ADA SEBELUM PASANG!)

> [!IMPORTANT]
> **PASTIKAN PAKET & RUNTIME WAJIB DI BAWAH INI SUDAH TERPASANG DI LINUX KAMU:**

| No | Komponen / Aplikasi | Status | Keterangan & Fungsi |
| :-: | :--- | :---: | :--- |
| **1** | **GTK 4 (`>= 4.10`) & libadwaita (`>= 1.5`)** | **WAJIB** | Runtime UI utama (`libgtk-4-1`, `libadwaita-1-0`, `librsvg2-common`) di X11 maupun Wayland. |
| **2** | **PolicyKit (`polkit` / `pkexec` + Auth Agent)** | **WAJIB** | Otorisasi aman tanpa daemon untuk `banyux-apphub-helper` saat menginstal/menghapus paket sistem (`APT` / `Pacman`). |
| **3** | **Package Manager OS (`apt` di BANYUX/Ubuntu, atau `pacman` di Arch)** | **WAJIB** | *Source of truth* paket native sistem (terdeteksi otomatis sesuai OS). |
| **4** | **Flatpak (`flatpak`)** | **Sangat Disarankan** | Untuk instalasi aplikasi desktop lintas-distro dari Flathub *(Flathub tidak pernah ditambahkan diam-diam; diaktifkan lewat persetujuan user di Settings)*. |
| **5** | **`curl`** | **Opsional** | Hanya dipakai jika kamu mengatur URL HTTPS katalog statis publik opsional di Settings. |

### Perintah Pasang Paket Wajib per Distro:

- **BANYUX OS / Ubuntu 24.04 LTS / Debian 13+ / Linux Mint 22** *(otomatis ditarik jika pasang lewat `.deb`!)*:
  ```bash
  sudo apt update
  sudo apt install -y libgtk-4-1 libadwaita-1-0 librsvg2-common policykit-1 flatpak curl desktop-file-utils
  ```
- **Arch Linux**:
  ```bash
  sudo pacman -Syu --needed gtk4 libadwaita librsvg polkit flatpak curl desktop-file-utils
  ```

---

# 📦 TUTORIAL PASANG & CARA PAKAI

### 1. Cara Pasang

- **Cara A: Pakai File `.deb` (BANYUX OS / Ubuntu 24.04 / Debian / Mint — Direkomendasikan)**
  ```bash
  sudo apt update
  sudo apt install -y ./banyux-app-hub_0.1.0_amd64.deb
  ```

- **Cara B: Pakai Script `install.sh` atau Bundle `.tar.gz` (Arch Linux / Ubuntu / Semua Distro `x86_64`)**
  ```bash
  tar -xzf banyux-app-hub-linux-amd64.tar.gz
  cd banyux-app-hub-0.1.0-linux-amd64
  sudo ./install.sh
  ```

- **Cara C: Build & Pasang dari Source (Arch `PKGBUILD` atau `scripts/install.sh`)**
  ```bash
  CARGO_BUILD_JOBS=1 bash scripts/build-release-assets.sh
  sudo bash scripts/install.sh
  ```

### 2. Cara Jalankan

> [!WARNING]
> **JANGAN jalankan `banyux-app-hub` pakai `sudo`!** Aplikasi GUI wajib dibuka sebagai user desktop biasa (`geteuid() != 0`).

```bash
# Buka GUI BANYUX App Hub:
banyux-app-hub

# Buka langsung ke halaman tertentu (misal Updates atau Settings):
banyux-app-hub --open-page updates

# Cek status backend package manager & kontrak JSON untuk BANYUX Control Center:
banyux-app-hub --doctor
banyux-app-hub --status-json
```

---

## Key Capabilities

- **Zero-Server Hybrid Store:** Bundled verified curated catalog (`catalog/apps.json` covering all 14 canonical categories) merged with live local `APT`, `Flatpak`, and official `Pacman` repository databases.
- **Ubuntu 24.04 Dummy-Snap Transparency:** Automatically detects transitional `snapd` wrapper `.deb` packages (`firefox`, `chromium-browser`, `thunderbird`) so default source priority prefers real `Flatpak` packages instead of silently installing `snapd`.
- **Stateless Privilege Separation:** `/usr/libexec/banyux-apphub-helper` links **zero** GTK/libadwaita libraries, accepts strictly validated `argv`, never invokes a shell, streams real `APT::Status-Fd` progress JSONL, and exits immediately (`0 MB` idle daemon RAM).
- **Phase-Safe Serialized Queue:** Single-worker FIFO `OperationManager` reports real percentages only when emitted by the backend (`Indeterminate` pulse otherwise) and disables cancellation once `dpkg`/`pacman` enters database commit.

---

## Documentation

- [Architecture](docs/architecture.md)
- [Catalog Schema](docs/catalog-schema.md)
- [Package Backends](docs/package-backends.md)
- [Security Model](docs/security.md)
- [Installation Flow](docs/installation-flow.md)
- [Offline Behavior](docs/offline-behavior.md)
- [Resource Budget & Celeron N4020 Benchmarks](docs/resource-budget.md)
- [Roadmap](docs/roadmap.md)
- [Security Policy](SECURITY.md)

## License

Licensed under **GNU General Public License v3.0 or later (`GPL-3.0-or-later`)** (`Copyright (C) 2026 Mukutist`). See [LICENSE](LICENSE).
