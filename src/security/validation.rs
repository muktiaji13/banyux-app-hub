// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Mukutist

use crate::error::AppHubError;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IdDomain {
    Apt,
    Pacman,
    FlatpakApp,
}

pub fn ensure_not_root(euid: u32) -> Result<(), AppHubError> {
    if euid == 0 {
        Err(AppHubError::RootForbidden)
    } else {
        Ok(())
    }
}

pub fn validate_package_id(domain: IdDomain, raw: &str) -> Result<(), AppHubError> {
    if raw.is_empty() || raw.len() > 255 {
        return Err(AppHubError::InvalidPackageId(
            "identifier must be 1..=255 bytes".to_string(),
        ));
    }
    if raw.starts_with('-') || raw.starts_with('.') || raw.contains('/') || raw.contains('\\') {
        return Err(AppHubError::InvalidPackageId(format!(
            "option or path prefix forbidden in '{}'",
            sanitize_display_text(raw)
        )));
    }
    if raw.bytes().any(|b| b.is_ascii_control() || b == b' ') {
        return Err(AppHubError::InvalidPackageId(
            "whitespace or control characters forbidden".to_string(),
        ));
    }

    match domain {
        IdDomain::Apt => validate_apt_id(raw),
        IdDomain::Pacman => validate_pacman_id(raw),
        IdDomain::FlatpakApp => validate_flatpak_app_id(raw),
    }
}

fn validate_apt_id(raw: &str) -> Result<(), AppHubError> {
    if raw.len() > 128 {
        return Err(AppHubError::InvalidPackageId(
            "APT package name exceeds 128 bytes".to_string(),
        ));
    }
    let mut bytes = raw.bytes();
    let Some(first) = bytes.next() else {
        return Err(AppHubError::InvalidPackageId("empty APT id".to_string()));
    };
    if !(first.is_ascii_lowercase() || first.is_ascii_digit()) {
        return Err(AppHubError::InvalidPackageId(format!(
            "APT package '{}' must start with [a-z0-9]",
            sanitize_display_text(raw)
        )));
    }
    for b in bytes {
        if !(b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'+' | b'.' | b'-')) {
            return Err(AppHubError::InvalidPackageId(format!(
                "invalid character in APT package '{}'",
                sanitize_display_text(raw)
            )));
        }
    }
    Ok(())
}

fn validate_pacman_id(raw: &str) -> Result<(), AppHubError> {
    if raw.len() > 128 {
        return Err(AppHubError::InvalidPackageId(
            "Pacman package name exceeds 128 bytes".to_string(),
        ));
    }
    let mut bytes = raw.bytes();
    let Some(first) = bytes.next() else {
        return Err(AppHubError::InvalidPackageId("empty Pacman id".to_string()));
    };
    if !(first.is_ascii_lowercase()
        || first.is_ascii_digit()
        || matches!(first, b'@' | b'_' | b'+'))
    {
        return Err(AppHubError::InvalidPackageId(format!(
            "Pacman package '{}' has invalid leading character",
            sanitize_display_text(raw)
        )));
    }
    for b in bytes {
        if !(b.is_ascii_lowercase()
            || b.is_ascii_digit()
            || matches!(b, b'@' | b'.' | b'_' | b'+' | b'-'))
        {
            return Err(AppHubError::InvalidPackageId(format!(
                "invalid character in Pacman package '{}'",
                sanitize_display_text(raw)
            )));
        }
    }
    Ok(())
}

fn validate_flatpak_app_id(raw: &str) -> Result<(), AppHubError> {
    let segments: Vec<&str> = raw.split('.').collect();
    if segments.len() < 3 {
        return Err(AppHubError::InvalidPackageId(format!(
            "Flatpak app ID '{}' must have at least 3 reverse-DNS segments",
            sanitize_display_text(raw)
        )));
    }
    for (idx, seg) in segments.iter().enumerate() {
        if seg.is_empty() {
            return Err(AppHubError::InvalidPackageId(
                "Flatpak app ID contains empty segment".to_string(),
            ));
        }
        let mut bytes = seg.bytes();
        let Some(first) = bytes.next() else {
            return Err(AppHubError::InvalidPackageId(
                "Flatpak app ID contains empty segment".to_string(),
            ));
        };
        if !(first.is_ascii_alphabetic() || first == b'_') {
            return Err(AppHubError::InvalidPackageId(format!(
                "Flatpak segment '{}' must start with ASCII letter or '_'",
                sanitize_display_text(seg)
            )));
        }
        let is_last = idx + 1 == segments.len();
        for b in bytes {
            let ok = b.is_ascii_alphanumeric() || b == b'_' || (b == b'-' && (is_last || idx > 0));
            if !ok {
                return Err(AppHubError::InvalidPackageId(format!(
                    "invalid character in Flatpak segment '{}'",
                    sanitize_display_text(seg)
                )));
            }
        }
    }
    Ok(())
}

pub fn validate_flatpak_remote(raw: &str) -> Result<(), AppHubError> {
    if raw.is_empty() || raw.len() > 64 {
        return Err(AppHubError::InvalidRemoteName(
            "remote name must be 1..=64 bytes".to_string(),
        ));
    }
    let mut bytes = raw.bytes();
    let Some(first) = bytes.next() else {
        return Err(AppHubError::InvalidRemoteName("empty remote".to_string()));
    };
    if !first.is_ascii_alphanumeric() {
        return Err(AppHubError::InvalidRemoteName(format!(
            "remote '{}' must start with [A-Za-z0-9]",
            sanitize_display_text(raw)
        )));
    }
    for b in bytes {
        if !(b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-')) {
            return Err(AppHubError::InvalidRemoteName(format!(
                "invalid character in remote '{}'",
                sanitize_display_text(raw)
            )));
        }
    }
    Ok(())
}

pub fn validate_https_url(raw: &str) -> Result<(), AppHubError> {
    let trimmed = raw.trim();
    if trimmed.len() < 10 || trimmed.len() > 512 {
        return Err(AppHubError::InvalidUrl(
            "URL length must be 10..=512 bytes".to_string(),
        ));
    }
    let Some(rest) = trimmed.strip_prefix("https://") else {
        return Err(AppHubError::InvalidUrl(
            "only https:// URLs are permitted".to_string(),
        ));
    };
    if trimmed
        .bytes()
        .any(|b| b.is_ascii_control() || b.is_ascii_whitespace())
    {
        return Err(AppHubError::InvalidUrl(
            "URL must not contain whitespace or control characters".to_string(),
        ));
    }
    let host = rest.split('/').next().unwrap_or("");
    if host.is_empty()
        || !host.contains('.')
        || host.starts_with('.')
        || host.ends_with('.')
        || host.contains('@')
    {
        return Err(AppHubError::InvalidUrl(format!(
            "invalid HTTPS host in '{}'",
            sanitize_display_text(trimmed)
        )));
    }
    Ok(())
}

pub fn sanitize_display_text(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for ch in raw.chars() {
        if ch == '\n' || ch == '\t' || !ch.is_control() {
            out.push(ch);
        }
    }
    out
}
