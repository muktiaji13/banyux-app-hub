# BANYUX App Hub v0.1.0 — End-User Installation Guide

> **Important:** Always run `banyux-app-hub` as your **normal desktop user** (never as `root` or via `sudo`).

## 1. Verify Checksums

```bash
sha256sum -c --ignore-missing SHA256SUMS
```

## 2. Install

### Option A — Ubuntu 24.04 LTS / BANYUX OS / Debian 13+ (`.deb`)

```bash
sudo apt update
sudo apt install -y ./banyux-app-hub_0.1.0_amd64.deb
```

### Option B — Standalone `install.sh` or Portable `.tar.gz` (Arch Linux / Ubuntu / Fedora)

```bash
tar -xzf banyux-app-hub-linux-amd64.tar.gz
cd banyux-app-hub-0.1.0-linux-amd64
sudo ./install.sh
```

## 3. Launch & Uninstall

- Launch from your desktop application menu (**BANYUX App Hub**) or run `banyux-app-hub`.
- Remove via `sudo apt remove -y banyux-app-hub` (Debian/Ubuntu) or `sudo ./uninstall.sh` (tarball). User configuration (`~/.config/banyux-app-hub/settings.toml`) is preserved unless `--purge-config` is passed.
