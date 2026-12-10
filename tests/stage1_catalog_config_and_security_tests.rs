// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Mukutist

use banyux_app_hub::catalog::cache::VersionedCacheStore;
use banyux_app_hub::catalog::loader::{bundled_catalog, load_effective_catalog};
use banyux_app_hub::catalog::schema::{CatalogBackendTag, CatalogCategory};
use banyux_app_hub::catalog::validation::validate_catalog;
use banyux_app_hub::config::settings::{AppSettings, SettingsStore, SourcePreference, ThemeMode};
use banyux_app_hub::error::AppHubError;
use banyux_app_hub::security::validation::{
    ensure_not_root, validate_flatpak_remote, validate_https_url, validate_package_id, IdDomain,
};
use std::collections::HashSet;
use std::fs;
use std::os::unix::fs::symlink;
use std::process::Command;

#[test]
fn bundled_catalog_parses_passes_strict_validation_and_covers_all_14_categories() {
    let doc = bundled_catalog().expect("bundled catalog must load and validate");
    assert_eq!(doc.schema_version, 1);
    assert!(
        doc.apps.len() >= 20,
        "expected >= 20 real curated apps, got {}",
        doc.apps.len()
    );
    validate_catalog(&doc).expect("bundled catalog must pass strict validator");

    let mut seen_ids = HashSet::new();
    let mut covered_categories = HashSet::new();
    for app in &doc.apps {
        assert!(
            seen_ids.insert(app.id.clone()),
            "duplicate app id: {}",
            app.id
        );
        assert!(!app.name.trim().is_empty());
        assert!(!app.summary.trim().is_empty());
        assert!(!app.description.trim().is_empty());
        assert!(!app.sources.is_empty());
        let hp = app
            .homepage
            .as_deref()
            .expect("curated catalog apps must include HTTPS homepage");
        validate_https_url(hp).expect("curated homepage must be valid https://");
        for cat in &app.categories {
            covered_categories.insert(*cat);
        }
        for src in &app.sources {
            let domain = match src.backend {
                CatalogBackendTag::Apt | CatalogBackendTag::Banyux => IdDomain::Apt,
                CatalogBackendTag::Pacman => IdDomain::Pacman,
                CatalogBackendTag::Flatpak => IdDomain::FlatpakApp,
            };
            validate_package_id(domain, &src.package_id).expect("valid catalog package_id");
            if let Some(remote) = &src.remote {
                validate_flatpak_remote(remote).expect("valid flatpak remote");
            }
        }
    }

    for cat in CatalogCategory::ALL {
        assert!(
            covered_categories.contains(&cat),
            "Canonical category {:?} ({}) has 0 curated apps",
            cat,
            cat.label()
        );
    }
}

#[test]
fn rejects_option_injection_path_traversal_and_malformed_ids_in_validator_and_helper() {
    let bad_apt = [
        "",
        "-y",
        "--assume-yes",
        "-oAPT::Update::Pre-Invoke::=id",
        "../evil.deb",
        "/tmp/evil.deb",
        "firefox;id",
        "FirefoxUpperCase",
        "pkg with space",
    ];
    for raw in bad_apt {
        assert!(
            matches!(
                validate_package_id(IdDomain::Apt, raw),
                Err(AppHubError::InvalidPackageId(_))
            ),
            "APT validator should reject {raw:?}"
        );
    }

    let bad_pacman = [
        "",
        "-Syu",
        "--noconfirm",
        "/tmp/pkg.tar.zst",
        "../evil",
        "extra/vlc",
        "bad$pkg",
    ];
    for raw in bad_pacman {
        assert!(
            matches!(
                validate_package_id(IdDomain::Pacman, raw),
                Err(AppHubError::InvalidPackageId(_))
            ),
            "Pacman validator should reject {raw:?}"
        );
    }

    let bad_flatpak = [
        "",
        "--system",
        "-y",
        "firefox",
        "org.SingleSegment",
        "org.mozilla..firefox",
        "org/mozilla/firefox",
    ];
    for raw in bad_flatpak {
        assert!(
            matches!(
                validate_package_id(IdDomain::FlatpakApp, raw),
                Err(AppHubError::InvalidPackageId(_))
            ),
            "Flatpak validator should reject {raw:?}"
        );
    }

    assert!(validate_package_id(IdDomain::Apt, "firefox").is_ok());
    assert!(validate_package_id(IdDomain::Apt, "g++").is_ok());
    assert!(validate_package_id(IdDomain::Apt, "libgtk-4-1").is_ok());
    assert!(validate_package_id(IdDomain::Pacman, "vlc").is_ok());
    assert!(validate_package_id(IdDomain::Pacman, "libc++").is_ok());
    assert!(validate_package_id(IdDomain::FlatpakApp, "org.mozilla.firefox").is_ok());
    assert!(validate_package_id(IdDomain::FlatpakApp, "io.github.seadve.Kooha").is_ok());

    assert!(validate_flatpak_remote("flathub").is_ok());
    assert!(validate_flatpak_remote("--user").is_err());
    assert!(validate_https_url("https://mukutist.my.id/apps.json").is_ok());
    assert!(validate_https_url("http://insecure.example.com/apps.json").is_err());
    assert!(validate_https_url("file:///etc/passwd").is_err());

    let helper_exe = env!("CARGO_BIN_EXE_banyux-apphub-helper");
    for bad_arg in [
        "--assume-yes",
        "-oAPT::Update::Pre-Invoke::=id",
        "/tmp/pkg.tar.zst",
    ] {
        let status = Command::new(helper_exe)
            .args(["--dry-run-validate", "apt", bad_arg])
            .status()
            .expect("invoke helper");
        assert!(
            !status.success(),
            "helper must exit non-zero for malicious package id {bad_arg:?}"
        );
    }
    let ok_status = Command::new(helper_exe)
        .args(["--dry-run-validate", "apt", "vlc"])
        .status()
        .expect("invoke helper valid");
    assert!(ok_status.success(), "helper must accept valid package id");
}

#[test]
fn rejects_corrupt_or_unknown_schema_catalog_and_recovers_to_bundled_catalog() {
    let tmp = std::env::temp_dir().join(format!("banyux_ah_stage1_cache_{}", std::process::id()));
    let _ = fs::remove_dir_all(&tmp);
    fs::create_dir_all(&tmp).unwrap();

    // 1. Unknown schema_version=99 remote catalog cache must fall back to bundled catalog
    fs::write(
        tmp.join("remote_catalog_v1.json"),
        r#"{"schema_version":99,"catalog_version":"99.0","apps":[]}"#,
    )
    .unwrap();
    let res = load_effective_catalog(&tmp).expect("must recover to bundled catalog");
    assert!(!res.from_remote_cache);
    assert_eq!(res.document.schema_version, 1);
    assert!(!res.warnings.is_empty());

    // 2. Truncated JSON in remote_catalog_v1.json must also fall back safely
    fs::write(
        tmp.join("remote_catalog_v1.json"),
        b"{\"schema_version\":1,\"apps\":[",
    )
    .unwrap();
    let res2 = load_effective_catalog(&tmp).expect("must recover from truncated json");
    assert!(!res2.from_remote_cache);
    assert!(!res2.warnings.is_empty());

    // 3. VersionedCacheStore round-trips valid payload and returns None on corrupt or stale fingerprint
    let store = VersionedCacheStore::new(tmp.clone());
    store
        .write_entry(
            "flatpak_index_v1.json",
            "mtime:123:size:456",
            &vec!["org.gimp.GIMP".to_string()],
        )
        .expect("write valid cache entry");
    let hit: Option<Vec<String>> =
        store.read_entry_if_fresh("flatpak_index_v1.json", "mtime:123:size:456", 3600);
    assert_eq!(hit, Some(vec!["org.gimp.GIMP".to_string()]));

    let miss_fp: Option<Vec<String>> =
        store.read_entry_if_fresh("flatpak_index_v1.json", "mtime:999:size:456", 3600);
    assert!(
        miss_fp.is_none(),
        "mismatched fingerprint must invalidate cache"
    );

    fs::write(tmp.join("flatpak_index_v1.json"), b"{corrupt-json").unwrap();
    let miss_corrupt: Option<Vec<String>> =
        store.read_entry_if_fresh("flatpak_index_v1.json", "mtime:123:size:456", 3600);
    assert!(
        miss_corrupt.is_none(),
        "corrupt cache JSON must return None cleanly"
    );

    let _ = fs::remove_dir_all(&tmp);
}

#[test]
fn enforces_non_root_guard_and_nofollow_symlink_protection_for_settings() {
    assert_eq!(ensure_not_root(0), Err(AppHubError::RootForbidden));
    assert_eq!(ensure_not_root(1000), Ok(()));

    let tmp = std::env::temp_dir().join(format!("banyux_ah_stage1_cfg_{}", std::process::id()));
    let _ = fs::remove_dir_all(&tmp);
    let cfg_dir = tmp.join("banyux-app-hub");
    fs::create_dir_all(&cfg_dir).unwrap();

    let store = SettingsStore::new(cfg_dir.clone());
    let initial = store.load().expect("missing settings.toml loads defaults");
    assert_eq!(initial.settings, AppSettings::default());
    assert!(!initial.had_corrupt_existing);

    // Corrupt settings.toml recovers defaults and preserves settings.toml.bak on save
    fs::write(cfg_dir.join("settings.toml"), b"not = = valid toml [[[ ").unwrap();
    let recovered = store
        .load()
        .expect("corrupt settings.toml recovers defaults");
    assert!(recovered.had_corrupt_existing);
    assert!(!recovered.warnings.is_empty());

    let updated = AppSettings {
        schema_version: 1,
        source_preference: SourcePreference::FlatpakFirst,
        theme: ThemeMode::Light,
        show_all_packages: true,
        custom_catalog_url:
            "https://raw.githubusercontent.com/muktiaji13/banyux-app-hub/main/catalog/apps.json"
                .to_string(),
    };
    store
        .save(&updated, recovered.had_corrupt_existing)
        .expect("atomic save succeeds");
    assert!(
        cfg_dir.join("settings.toml.bak").is_file(),
        "corrupt settings.toml must be preserved as settings.toml.bak"
    );
    let reloaded = store.load().expect("reload saved settings");
    assert_eq!(reloaded.settings, updated);

    // Symlinked settings.toml must be rejected by O_NOFOLLOW
    fs::remove_file(cfg_dir.join("settings.toml")).unwrap();
    let outside = tmp.join("victim.txt");
    fs::write(&outside, b"secret").unwrap();
    symlink(&outside, cfg_dir.join("settings.toml")).unwrap();
    assert!(
        matches!(store.load(), Err(AppHubError::UnsafePath(_))),
        "symlinked settings.toml must be rejected via O_NOFOLLOW"
    );
    assert!(
        matches!(store.save(&updated, false), Err(AppHubError::UnsafePath(_))),
        "saving over symlinked settings.toml must be rejected"
    );
    assert_eq!(fs::read(&outside).unwrap(), b"secret");

    let _ = fs::remove_dir_all(&tmp);
}
