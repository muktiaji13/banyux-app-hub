# BANYUX App Hub (`org.banyux.AppHub`)

Native, lightweight **Rust + GTK4/libadwaita** Linux Application Store & Package Manager Frontend (`v0.1.3`) for **BANYUX OS** (Ubuntu 24.04 LTS base), **Ubuntu/Debian**, and **Arch Linux** workstations. It combines BANYUX's curated catalog (`catalog/apps.json`) with live **APT**, **Flatpak**, and official **Pacman** repositories while keeping the OS package managers as the sole source of truth (`0` private servers, `0` background daemons).

---

# ⚠️ REQUIREMENTS (WAJIB ADA SEBELUM PASANG!)

> [!IMPORTANT]
> **BACA INI TERLEBIH DAHULU! PASTIKAN PAKET & RUNTIME WAJIB DI BAWAH INI SUDAH TERPASANG DI LINUX KAMU SEBELUM MEMASANG & MENJALANKAN BANYUX APP HUB:**

| No | Komponen / Aplikasi | Status | Keterangan & Fungsi |
| :-: | :--- | :---: | :--- |
| **1** | **GTK 4 (`>= 4.10`) & libadwaita (`>= 1.5`)** | **WAJIB** | Library GUI utama (`libgtk-4-1`, `libadwaita-1-0`, `librsvg2-common` di Ubuntu/BANYUX; `gtk4`, `libadwaita`, `librsvg` di Arch) untuk X11 maupun Wayland. |
| **2** | **PolicyKit (`polkit` / `pkexec`) + Desktop Auth Agent** | **WAJIB** | Otorisasi password GUI aman tanpa daemon untuk `/usr/libexec/banyux-apphub-helper` saat install/hapus paket sistem (`APT`/`Pacman`). *(Jika pakai WM minimal seperti Hyprland/i3/Sway, pastikan agen seperti `polkit-gnome`, `polkit-kde-agent`, atau `lxqt-policykit` aktif!)*. |
| **3** | **Package Manager OS (`apt` di BANYUX/Ubuntu, atau `pacman` di Arch)** | **WAJIB** | *Source of truth* paket native sistem (terdeteksi otomatis sesuai distro). |
| **4** | **Flatpak (`flatpak`)** | **Sangat Disarankan** | Untuk instalasi aplikasi desktop lintas-distro dari Flathub *(Flathub tidak pernah ditambahkan diam-diam; diaktifkan lewat persetujuan user di tab Settings)*. |
| **5** | **`curl` & `desktop-file-utils`** | **Disarankan** | `curl` dipakai untuk download `install.sh` / refresh katalog HTTPS opsional; `desktop-file-utils` memperbarui daftar icon aplikasi di menu desktop. |

### Perintah Pasang Paket Wajib per Distro:

- **BANYUX OS / Ubuntu 24.04 LTS / Debian 13+ / Linux Mint 22** *(otomatis ditarik jika pasang lewat file `.deb`!)*:
  ```bash
  sudo apt update
  sudo apt install -y libgtk-4-1 libadwaita-1-0 librsvg2-common pkexec polkitd flatpak curl desktop-file-utils
  ```
- **Arch Linux**:
  ```bash
  sudo pacman -Syu --needed gtk4 libadwaita librsvg polkit polkit-gnome flatpak curl desktop-file-utils
  ```

---

# 📦 TUTORIAL PASANG & CARA PAKAI

Download file rilis dari halaman **[GitHub Releases](https://github.com/muktiaji13/banyux-app-hub/releases/latest)**:
- **`banyux-app-hub_0.1.3_amd64.deb`** -> BANYUX OS / Ubuntu 24.04 / Debian / Linux Mint
- **`install.sh`** atau **`banyux-app-hub-linux-amd64.tar.gz`** -> Arch Linux / Fedora / semua distro `x86_64`

### 1. Cara Pasang

- **Cara A: Pakai File `.deb` (BANYUX OS / Ubuntu 24.04 / Debian / Mint, Direkomendasikan)**
  ```bash
  sudo apt update
  sudo apt install -y ./banyux-app-hub_0.1.3_amd64.deb
  ```

- **Cara B: Pakai Script `install.sh` Otomatis 1-Baris dari GitHub Release (Arch Linux / Ubuntu / Semua Distro `x86_64`)**
  ```bash
  curl -fsSLO https://github.com/muktiaji13/banyux-app-hub/releases/latest/download/install.sh
  chmod +x install.sh
  sudo ./install.sh
  ```

- **Cara C: Pakai Bundle `.tar.gz` Portable**
  ```bash
  tar -xzf banyux-app-hub-linux-amd64.tar.gz
  cd banyux-app-hub-0.1.3-linux-amd64
  sudo ./install.sh          # Pasang lengkap ke /usr (beserta Polkit helper)
  # atau tanpa sudo (khusus browse & Flatpak --user):
  ./install.sh --user        # Pasang ke ~/.local
  ```

- **Cara D: Pasang Langsung dari Folder Source / Hasil Build Local**
  ```bash
  CARGO_BUILD_JOBS=1 bash scripts/build-release-assets.sh
  sudo bash scripts/install.sh
  ```

### 2. Cara Jalankan

> [!WARNING]
> **JANGAN jalankan `banyux-app-hub` pakai `sudo`!** Aplikasi GUI wajib dibuka sebagai user desktop biasa (`geteuid() != 0`), baik dari menu aplikasi desktop (**BANYUX App Hub**) maupun terminal biasa.

```bash
# Buka GUI BANYUX App Hub:
banyux-app-hub

# Buka langsung ke halaman tertentu (misal Updates, Installed, atau Settings):
banyux-app-hub --open-page updates

# Cek status backend package manager & kontrak JSON untuk BANYUX Control Center:
banyux-app-hub --doctor
banyux-app-hub --status-json
```

---

## Key Capabilities

- **Zero-Server Hybrid Store:** Bundled verified curated catalog (`catalog/apps.json` covering all 14 canonical categories) merged with live local `APT`, `Flatpak`, and official `Pacman` repository databases.
- **Ubuntu 24.04 Dummy-Snap Transparency:** Automatically detects transitional `snapd` wrapper `.deb` packages (`firefox`, `chromium-browser`, `thunderbird`) so default source priority prefers real `Flatpak` packages instead of silently installing `snapd`.
- **Stateless Privilege Separation:** `/usr/libexec/banyux-apphub-helper` links **zero** GTK/libadwaita libraries, accepts strictly validated `argv`, never invokes a shell, streams real `APT::Status-Fd=3` progress JSONL, and exits immediately (`0 MB` idle daemon RAM).
- **Phase-Safe Serialized Queue:** Single-worker FIFO `OperationManager` reports real percentages only when emitted by the backend (`Indeterminate` pulse otherwise) and atomically disables cancellation once `dpkg`/`pacman` enters database commit.

---

## Documentation

- [End-User Release Install Guide](packaging/release/INSTALL.md)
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
