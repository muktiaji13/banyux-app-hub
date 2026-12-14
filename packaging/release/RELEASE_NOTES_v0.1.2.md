# ⚠️ REQUIREMENTS (WAJIB ADA SEBELUM PASANG!)

> [!IMPORTANT]
> **PASTIKAN PAKET & RUNTIME WAJIB DI BAWAH INI SUDAH TERPASANG DI LINUX KAMU SEBELUM PASANG BANYUX APP HUB:**

| No | Komponen / Aplikasi | Status | Keterangan & Fungsi |
| :-: | :--- | :---: | :--- |
| **1** | **GTK 4 (`>= 4.10`) & libadwaita (`>= 1.5`)** | **WAJIB** | Runtime UI utama (`libgtk-4-1`, `libadwaita-1-0`, `librsvg2-common` di Ubuntu/BANYUX; `gtk4`, `libadwaita`, `librsvg` di Arch). |
| **2** | **PolicyKit (`polkit` / `pkexec`) + Desktop Auth Agent** | **WAJIB** | Untuk dialog password aman saat menginstal/menghapus paket sistem (`APT`/`Pacman`) tanpa background daemon. |
| **3** | **Package Manager OS (`apt` atau `pacman`)** | **WAJIB** | *Source of truth* paket native sistem. |
| **4** | **Flatpak (`flatpak`) & `curl`** | **Sangat Disarankan** | Dukungan aplikasi desktop Flathub lintas-distro & download otomatis `install.sh`. |

- **BANYUX OS / Ubuntu 24.04 LTS / Debian 13+ / Mint 22** *(otomatis terpasang jika pakai `.deb`)*:
  ```bash
  sudo apt update && sudo apt install -y libgtk-4-1 libadwaita-1-0 librsvg2-common pkexec polkitd flatpak curl desktop-file-utils
  ```
- **Arch Linux**:
  ```bash
  sudo pacman -Syu --needed gtk4 libadwaita librsvg polkit polkit-gnome flatpak curl desktop-file-utils
  ```

---

# 📦 TUTORIAL PASANG (`v0.1.2`)

### Apa yang Baru di v0.1.2
- Fail-closed archive SHA-256 & GPG keyring validation serta proteksi symlink ekstraksi tar.
- Katalog BANYUX Official sudah mencakup `banyux-rust-browser` dan versi fallback terbaru untuk seluruh suite aplikasi BANYUX.
- Window otomatis maximize saat dibuka dengan renderer Cairo default.

### Cara A: File `.deb` (BANYUX OS / Ubuntu 24.04 / Debian / Mint)
```bash
sudo apt update
sudo apt install -y ./banyux-app-hub_0.1.2_amd64.deb
```

### Cara B: Script `install.sh` Otomatis 1-Baris (Arch Linux / Ubuntu / Semua Distro `x86_64`)
```bash
curl -fsSLO https://github.com/muktiaji13/banyux-app-hub/releases/download/v0.1.2/install.sh
chmod +x install.sh
sudo ./install.sh
```

### Cara C: Bundle `.tar.gz` Portable
```bash
tar -xzf banyux-app-hub-linux-amd64.tar.gz
cd banyux-app-hub-0.1.2-linux-amd64
sudo ./install.sh
```

> **Catatan Penting:** Buka **BANYUX App Hub** dari menu aplikasi desktop atau jalankan `banyux-app-hub` sebagai **user biasa** (jangan pakai `sudo`).
