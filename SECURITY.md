# Security Policy — BANYUX App Hub (`org.banyux.AppHub`)

## Core Security Invariants

1. **Non-Root GUI Enforcement:** `banyux-app-hub` checks `geteuid()` at startup and refuses to run as `root` (`UID 0`).
2. **Zero Arbitrary Shell Execution:** Neither `banyux-app-hub` nor `/usr/libexec/banyux-apphub-helper` invokes `sh`, `bash`, or string-interpolated command lines. Every subprocess receives discrete validated `argv` elements with `--` option terminators where supported.
3. **Dual-Boundary Input Validation:** Package identifiers and Flatpak remote names are validated against strict ASCII grammars in unprivileged user space *and* re-validated independently inside `banyux-apphub-helper` after environment sanitization.
4. **No Silent Repository Addition:** Third-party repositories (including Flathub) are never added without explicit user consent.
5. **No Direct Package Database Mutation:** `/var/lib/dpkg`, `/var/lib/pacman`, and `/var/lib/flatpak` are read-only inputs; all mutations are delegated to `apt-get`, `pacman`, and `flatpak` with GPG signature verification intact.
6. **Symlink-Safe XDG Persistence:** Config (`~/.config/banyux-app-hub/settings.toml`) and cache (`~/.cache/banyux-app-hub/*`) reads and atomic writes enforce `O_NOFOLLOW`.

## Reporting a Vulnerability

Report security issues privately to **`security@mukutist.my.id`** with steps to reproduce and affected OS/version details.
