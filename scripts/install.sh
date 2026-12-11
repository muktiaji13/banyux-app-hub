#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-3.0-or-later
# Copyright (C) 2026 Mukutist
set -euo pipefail
umask 022

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "${SCRIPT_DIR}/.." && pwd)"

PREFIX="/usr"
GUI_BIN=""
HELPER_BIN=""

while [[ $# -gt 0 ]]; do
    case "$1" in
        --prefix) PREFIX="$2"; shift 2 ;;
        --prefix=*) PREFIX="${1#*=}"; shift ;;
        --user) PREFIX="${HOME}/.local"; shift ;;
        --binary) GUI_BIN="$2"; shift 2 ;;
        --helper-binary) HELPER_BIN="$2"; shift 2 ;;
        *) echo "Unknown option: $1" >&2; exit 1 ;;
    esac
done

if [[ -z "${GUI_BIN}" ]]; then
    if [[ -f "${REPO_ROOT}/banyux-app-hub" ]]; then
        GUI_BIN="${REPO_ROOT}/banyux-app-hub"
    else
        GUI_BIN="${REPO_ROOT}/target/release/banyux-app-hub"
    fi
fi

if [[ -z "${HELPER_BIN}" ]]; then
    if [[ -f "${REPO_ROOT}/banyux-apphub-helper" ]]; then
        HELPER_BIN="${REPO_ROOT}/banyux-apphub-helper"
    else
        HELPER_BIN="${REPO_ROOT}/target/release/banyux-apphub-helper"
    fi
fi

[[ -f "${GUI_BIN}" ]] || { echo "Error: GUI binary not found at ${GUI_BIN}" >&2; exit 1; }
[[ -f "${HELPER_BIN}" ]] || { echo "Error: Helper binary not found at ${HELPER_BIN}" >&2; exit 1; }

install -Dm0755 "${GUI_BIN}" "${PREFIX}/bin/banyux-app-hub"
install -Dm0755 "${HELPER_BIN}" "${PREFIX}/libexec/banyux-apphub-helper"
install -Dm0644 "${REPO_ROOT}/catalog/apps.json" "${PREFIX}/share/banyux-app-hub/catalog/apps.json"
install -Dm0644 "${REPO_ROOT}/packaging/polkit/org.banyux.AppHub.policy" "${PREFIX}/share/polkit-1/actions/org.banyux.AppHub.policy"
install -Dm0644 "${REPO_ROOT}/data/org.banyux.AppHub.desktop" "${PREFIX}/share/applications/org.banyux.AppHub.desktop"
if [[ "${PREFIX}" != "/usr" && "${PREFIX}" != */usr ]]; then
    sed -i "s|^Exec=banyux-app-hub|Exec=${PREFIX}/bin/banyux-app-hub|g" \
        "${PREFIX}/share/applications/org.banyux.AppHub.desktop"
    sed -i "s|^TryExec=banyux-app-hub|TryExec=${PREFIX}/bin/banyux-app-hub|g" \
        "${PREFIX}/share/applications/org.banyux.AppHub.desktop"
fi
install -Dm0644 "${REPO_ROOT}/data/icons/hicolor/scalable/apps/org.banyux.AppHub.svg" "${PREFIX}/share/icons/hicolor/scalable/apps/org.banyux.AppHub.svg"

for sz in 16 24 32 48 64 128 256 512; do
    src_png="${REPO_ROOT}/data/icons/hicolor/${sz}x${sz}/apps/org.banyux.AppHub.png"
    if [[ -f "${src_png}" ]]; then
        install -Dm0644 "${src_png}" "${PREFIX}/share/icons/hicolor/${sz}x${sz}/apps/org.banyux.AppHub.png"
    fi
done

if command -v update-desktop-database >/dev/null 2>&1; then
    update-desktop-database "${PREFIX}/share/applications" >/dev/null 2>&1 || true
fi
if command -v gtk-update-icon-cache >/dev/null 2>&1; then
    gtk-update-icon-cache -f -t "${PREFIX}/share/icons/hicolor" >/dev/null 2>&1 || true
fi

echo "[BANYUX App Hub] Installed cleanly under ${PREFIX}."
if [[ "${PREFIX}" != "/usr" && "${PREFIX}" != *"/pkg/usr" ]]; then
    echo "[Note] Installed in user/custom prefix (${PREFIX}). Browse/Search and user-scope Flatpak work immediately; run 'sudo bash scripts/install.sh' to register /usr/libexec/banyux-apphub-helper with PolicyKit for system APT/Pacman installs."
fi
