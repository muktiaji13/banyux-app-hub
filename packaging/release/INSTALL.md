# BANYUX App Hub v0.1.0 — End-User Installation Guide

# ⚠️ REQUIREMENTS (WAJIB ADA SEBELUM PASANG!)

Pastikan komponen wajib berikut sudah terpasang di sistem Linux `x86_64` kamu:
1. **GTK 4 (`>= 4.10`) & libadwaita (`>= 1.5`)** + `librsvg`
2. **PolicyKit (`polkit` / `pkexec`) + Desktop Auth Agent** (`polkit-gnome` / `polkit-kde-agent` / `lxqt-policykit`)
3. **Package Manager OS** (`apt` di BANYUX OS/Ubuntu/Debian, atau `pacman` di Arch Linux)
4. **Flatpak (`flatpak`)** *(sangat disarankan untuk aplikasi desktop lintas-distro)* & **`curl`**

- **BANYUX OS / Ubuntu 24.04 LTS / Debian 13+:**
  ```bash
  sudo apt update
  sudo apt install -y libgtk-4-1 libadwaita-1-0 librsvg2-common pkexec polkitd flatpak curl desktop-file-utils
  ```
- **Arch Linux:**
  ```bash
  sudo pacman -Syu --needed gtk4 libadwaita librsvg polkit polkit-gnome flatpak curl desktop-file-utils
  ```

> **Penting:** Selalu jalankan `banyux-app-hub` sebagai **user desktop biasa** (JANGAN pakai `sudo banyux-app-hub`).

---

## 1. Verifikasi Checksum (Opsional tapi Disarankan)

```bash
sha256sum -c --ignore-missing SHA256SUMS
```

## 2. Cara Pasang

### Cara A — BANYUX OS / Ubuntu 24.04 LTS / Debian 13+ (`.deb`)

```bash
sudo apt update
sudo apt install -y ./banyux-app-hub_0.1.0_amd64.deb
```

### Cara B — Script `install.sh` Otomatis (Arch Linux / Ubuntu / Fedora)

```bash
curl -fsSLO https://github.com/muktiaji13/banyux-app-hub/releases/latest/download/install.sh
chmod +x install.sh
sudo ./install.sh
```

### Cara C — Bundle Portable `.tar.gz`

```bash
tar -xzf banyux-app-hub-linux-amd64.tar.gz
cd banyux-app-hub-0.1.0-linux-amd64
sudo ./install.sh
```

## 3. Jalankan & Hapus Instalasi

- Buka dari menu aplikasi desktop (**BANYUX App Hub**) atau ketik `banyux-app-hub` di terminal.
- Hapus instalasi lewat `sudo apt remove -y banyux-app-hub` (Debian/Ubuntu) atau `sudo ./uninstall.sh` (tarball). Konfigurasi user (`~/.config/banyux-app-hub/settings.toml`) tetap aman kecuali ditambahkan `--purge-config`.
