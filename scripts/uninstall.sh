#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-3.0-or-later
# Copyright (C) 2026 Mukutist
set -euo pipefail

PREFIX="/usr"
PURGE_CONFIG=0

while [[ $# -gt 0 ]]; do
    case "$1" in
        --prefix) PREFIX="$2"; shift 2 ;;
        --prefix=*) PREFIX="${1#*=}"; shift ;;
        --user) PREFIX="${HOME}/.local"; shift ;;
        --purge-config) PURGE_CONFIG=1; shift ;;
        *) echo "Unknown option: $1" >&2; exit 1 ;;
    esac
done

rm -f "${PREFIX}/bin/banyux-app-hub"
rm -f "${PREFIX}/libexec/banyux-apphub-helper"
rm -rf "${PREFIX}/share/banyux-app-hub"
rm -f "${PREFIX}/share/polkit-1/actions/org.banyux.AppHub.policy"
rm -f "${PREFIX}/share/applications/org.banyux.AppHub.desktop"
rm -f "${PREFIX}/share/icons/hicolor/scalable/apps/org.banyux.AppHub.svg"

for sz in 16 24 32 48 64 128 256 512; do
    rm -f "${PREFIX}/share/icons/hicolor/${sz}x${sz}/apps/org.banyux.AppHub.png"
done

if [[ "${PURGE_CONFIG}" -eq 1 ]]; then
    CFG_BASE="${XDG_CONFIG_HOME:-${HOME:-/nonexistent}/.config}"
    CACHE_BASE="${XDG_CACHE_HOME:-${HOME:-/nonexistent}/.cache}"
    rm -rf "${CFG_BASE}/banyux-app-hub" "${CACHE_BASE}/banyux-app-hub"
fi

echo "[BANYUX App Hub] Uninstalled from ${PREFIX} (user config preserved unless --purge-config)."
