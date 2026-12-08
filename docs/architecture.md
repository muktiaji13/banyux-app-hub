# BANYUX App Hub — System Architecture

## Overview

BANYUX App Hub (`org.banyux.AppHub`) separates unprivileged desktop UI & discovery from privileged package mutations across two binaries:

1. **`/usr/bin/banyux-app-hub` (Unprivileged GTK4 + `libadwaita v1.5` Store):**
   - Loads & validates the curated BANYUX catalog (`catalog/apps.json` or optional cached HTTPS static JSON).
   - Streams local compressed package manager databases (`APT`, `Flatpak`, `Pacman`) into `(mtime, size)`-fingerprinted caches under `~/.cache/banyux-app-hub/`.
   - Merges multi-source apps and runs 7-tier deterministic in-memory search with `150 ms` one-shot UI debounce and `0` idle polling timers.
   - Dispatches all package mutations to a single serialized `OperationManager` background worker thread.
2. **`/usr/libexec/banyux-apphub-helper` (Stateless PolicyKit Helper):**
   - Invoked via `pkexec` under `org.banyux.AppHub.policy` (`auth_admin_keep`).
   - Links **zero** GUI libraries (`gtk4` / `libadwaita` disabled at compile time), scrubs environment variables, re-validates host OS & package identifiers, executes `apt-get` (`APT::Status-Fd=1`) or `pacman` (`--noprogressbar`), streams JSONL phase/progress events to stdout, and exits immediately (`0 MB` persistent RAM).
