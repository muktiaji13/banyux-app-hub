#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-3.0-or-later
# Copyright (C) 2026 Mukutist
set -euo pipefail
umask 022

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "${SCRIPT_DIR}/.." && pwd)"

OUT_DIR=""
GUI_BIN=""
HELPER_BIN=""
VERSION=""

while [[ $# -gt 0 ]]; do
    case "$1" in
        --out-dir) OUT_DIR="$2"; shift 2 ;;
        --binary) GUI_BIN="$2"; shift 2 ;;
        --helper-binary) HELPER_BIN="$2"; shift 2 ;;
        --version) VERSION="$2"; shift 2 ;;
        *) echo "Unknown option: $1" >&2; exit 1 ;;
    esac
done

if [[ -z "${VERSION}" ]]; then
    VERSION="$(awk -F'"' '/^version = / { print $2; exit }' "${REPO_ROOT}/Cargo.toml")"
fi
if [[ -z "${OUT_DIR}" ]]; then
    OUT_DIR="${REPO_ROOT}/target/debian"
fi
if [[ -z "${GUI_BIN}" ]]; then
    GUI_BIN="${REPO_ROOT}/target/release/banyux-app-hub"
fi
if [[ -z "${HELPER_BIN}" ]]; then
    HELPER_BIN="${REPO_ROOT}/target/release/banyux-apphub-helper"
fi

mkdir -p "${OUT_DIR}"
WORK="$(mktemp -d "${TMPDIR:-/tmp}/banyux-ah-deb.XXXXXX")"
trap 'rm -rf "${WORK}"' EXIT

STAGE="${WORK}/pkg"
mkdir -p "${STAGE}/DEBIAN"
bash "${SCRIPT_DIR}/install.sh" \
    --prefix "${STAGE}/usr" \
    --binary "${GUI_BIN}" \
    --helper-binary "${HELPER_BIN}"

install -Dm0644 "${REPO_ROOT}/packaging/debian/copyright" "${STAGE}/usr/share/doc/banyux-app-hub/copyright"
strip --strip-unneeded "${STAGE}/usr/bin/banyux-app-hub" "${STAGE}/usr/libexec/banyux-apphub-helper" || true

INSTALLED_KB="$(du -sk "${STAGE}/usr" | awk '{print $1}')"
cat > "${STAGE}/DEBIAN/control" <<EOF
Package: banyux-app-hub
Version: ${VERSION}
Section: admin
Priority: optional
Architecture: amd64
Installed-Size: ${INSTALLED_KB}
Depends: libc6 (>= 2.34), libgtk-4-1 (>= 4.10), libadwaita-1-0 (>= 1.5), pkexec | policykit-1, apt, curl, ca-certificates, librsvg2-common
Recommends: flatpak, desktop-file-utils
Maintainer: Mukutist <banyux-dev@mukutist.my.id>
Homepage: https://mukutist.my.id
Description: Lightweight native GTK4 + libadwaita application store for BANYUX OS
 BANYUX App Hub unites a verified local curated application catalog with
 live APT and Flatpak package management, zero background daemons, transparent
 source selection, and stateless PolicyKit privilege separation.
EOF

chmod 0755 "${STAGE}/DEBIAN"
chmod 0644 "${STAGE}/DEBIAN/control"
find "${STAGE}" -type d -exec chmod 0755 {} +

DEB_OUT="${OUT_DIR}/banyux-app-hub_${VERSION}_amd64.deb"
rm -f "${DEB_OUT}"

if command -v dpkg-deb >/dev/null 2>&1; then
    dpkg-deb --build --root-owner-group "${STAGE}" "${DEB_OUT}"
else
    AR_WORK="${WORK}/ar"
    mkdir -p "${AR_WORK}"
    printf "2.0\n" > "${AR_WORK}/debian-binary"
    GZIP=-n tar --format=gnu --owner=root:0 --group=root:0 --sort=name -C "${STAGE}/DEBIAN" -czf "${AR_WORK}/control.tar.gz" .
    GZIP=-n tar --format=gnu --owner=root:0 --group=root:0 --sort=name -C "${STAGE}" --exclude='./DEBIAN' -czf "${AR_WORK}/data.tar.gz" ./usr
    (cd "${AR_WORK}" && ar rcs "${DEB_OUT}" debian-binary control.tar.gz data.tar.gz)
fi
chmod 0644 "${DEB_OUT}"
echo "[BANYUX App Hub .deb] Built ${DEB_OUT}"
