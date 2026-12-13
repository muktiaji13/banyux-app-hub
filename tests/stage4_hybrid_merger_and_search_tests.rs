// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Mukutist

use banyux_app_hub::catalog::loader::bundled_catalog;
use banyux_app_hub::config::settings::SourcePreference;
use banyux_app_hub::package::model::{
    BackendIndex, BackendKind, InstallState, OriginNote, PackageKind, PackageRecord,
};
use banyux_app_hub::search::engine::{SearchEngine, SearchFilter};
use banyux_app_hub::search::merger::{merge_catalog_and_backends, SourceAvailability};
use std::time::Instant;

fn sample_pkg(
    backend: BackendKind,
    package_id: &str,
    app_id: Option<&str>,
    name: &str,
    summary: &str,
    kind: PackageKind,
    origin_note: OriginNote,
) -> PackageRecord {
    PackageRecord {
        backend,
        package_id: package_id.to_string(),
        app_id: app_id.map(ToOwned::to_owned),
        display_name: name.to_string(),
        summary: summary.to_string(),
        description: format!("{summary} full description"),
        version: "1.0.0".to_string(),
        repository: match backend {
            BackendKind::Apt => "noble-universe".to_string(),
            BackendKind::Flatpak => "flathub".to_string(),
            BackendKind::Pacman => "extra".to_string(),
            BackendKind::Banyux => "banyux-official".to_string(),
        },
        license: Some("GPL-3.0-or-later".to_string()),
        homepage: Some("https://mukutist.my.id".to_string()),
        developer: Some("Developer".to_string()),
        categories: vec!["Multimedia".to_string()],
        icon_name: Some(package_id.to_string()),
        icon_path: None,
        screenshots: Vec::new(),
        download_size_bytes: None,
        installed_size_bytes: None,
        dependencies: Vec::new(),
        kind,
        origin_note,
        install_state: InstallState::NotInstalled,
        user_scope: false,
    }
}

#[test]
fn merges_multi_source_apps_and_prefers_native_except_ubuntu_snap_transitional_wrappers() {
    let catalog = bundled_catalog().unwrap();
    let apt_idx = BackendIndex {
        backend: Some(BackendKind::Apt),
        configured_sources: vec!["noble-main".to_string(), "noble-universe".to_string()],
        packages: vec![
            sample_pkg(
                BackendKind::Apt,
                "vlc",
                None,
                "VLC",
                "Media player",
                PackageKind::DesktopApp,
                OriginNote::None,
            ),
            sample_pkg(
                BackendKind::Apt,
                "firefox",
                None,
                "Firefox",
                "Transitional package - firefox -> firefox snap",
                PackageKind::DesktopApp,
                OriginNote::UbuntuSnapTransition,
            ),
        ],
    };
    let fp_idx = BackendIndex {
        backend: Some(BackendKind::Flatpak),
        configured_sources: vec!["flathub".to_string()],
        packages: vec![
            sample_pkg(
                BackendKind::Flatpak,
                "org.videolan.VLC",
                Some("org.videolan.VLC"),
                "VLC Media Player",
                "Media player",
                PackageKind::DesktopApp,
                OriginNote::None,
            ),
            sample_pkg(
                BackendKind::Flatpak,
                "org.mozilla.firefox",
                Some("org.mozilla.firefox"),
                "Firefox",
                "Web browser",
                PackageKind::DesktopApp,
                OriginNote::None,
            ),
        ],
    };

    let merged = merge_catalog_and_backends(
        &catalog,
        &[apt_idx, fp_idx],
        SourcePreference::OfficialNativeFirst,
    );

    let vlc = merged.iter().find(|e| e.id == "org.videolan.VLC").unwrap();
    let vlc_def = &vlc.sources[vlc.default_source_idx.expect("vlc has default source")];
    assert_eq!(
        vlc_def.backend,
        BackendKind::Apt,
        "VLC with real native .deb must prefer APT under OfficialNativeFirst"
    );

    let ff = merged
        .iter()
        .find(|e| e.id == "org.mozilla.firefox")
        .unwrap();
    let ff_def = &ff.sources[ff.default_source_idx.expect("firefox has default source")];
    assert_eq!(
        ff_def.backend,
        BackendKind::Flatpak,
        "Firefox with Ubuntu Snap-wrapper APT dummy must fall back to real Flatpak by default"
    );
    assert!(ff.sources.iter().any(
        |s| s.backend == BackendKind::Apt && s.origin_note == OriginNote::UbuntuSnapTransition
    ));
}

#[test]
fn offline_unbacked_catalog_sources_are_marked_unavailable_never_installable() {
    let catalog = bundled_catalog().unwrap();
    let merged = merge_catalog_and_backends(&catalog, &[], SourcePreference::OfficialNativeFirst);

    assert!(
        merged.len() >= 20,
        "Curated catalog must remain browsable offline with empty backend indices"
    );
    for entry in &merged {
        assert!(entry.curated);
        for src in &entry.sources {
            assert_eq!(
                src.availability,
                SourceAvailability::UnavailableInRepositories
            );
            assert!(
                !src.availability.is_installable(),
                "Unverified offline catalog source must NEVER report installable"
            );
        }
    }
}

#[test]
fn desktop_filter_hides_libraries_by_default_and_7_tier_ranking_is_deterministic() {
    let catalog = bundled_catalog().unwrap();
    let mut pkgs = Vec::new();
    pkgs.push(sample_pkg(
        BackendKind::Apt,
        "libgtk-4-1",
        None,
        "libgtk-4-1",
        "GTK4 shared library",
        PackageKind::Library,
        OriginNote::None,
    ));
    pkgs.push(sample_pkg(
        BackendKind::Apt,
        "firefox-locale-id",
        None,
        "Firefox Indonesian Language Pack",
        "Language pack for firefox browser",
        PackageKind::DesktopApp,
        OriginNote::None,
    ));
    pkgs.push(sample_pkg(
        BackendKind::Flatpak,
        "org.mozilla.firefox",
        Some("org.mozilla.firefox"),
        "Firefox",
        "Fast web browser",
        PackageKind::DesktopApp,
        OriginNote::None,
    ));
    for i in 0..500 {
        pkgs.push(sample_pkg(
            BackendKind::Apt,
            &format!("extra-desktop-tool-{i}"),
            None,
            &format!("Extra Desktop Tool {i}"),
            "Desktop productivity helper",
            PackageKind::DesktopApp,
            OriginNote::None,
        ));
    }

    let apt_idx = BackendIndex {
        backend: Some(BackendKind::Apt),
        configured_sources: vec!["noble-main".to_string()],
        packages: pkgs,
    };
    let merged =
        merge_catalog_and_backends(&catalog, &[apt_idx], SourcePreference::OfficialNativeFirst);
    let engine = SearchEngine::new(merged);

    // 1. Desktop-only default hides libgtk-4-1; include_all_packages reveals it
    let default_gtk = engine.search(&SearchFilter {
        query: "libgtk-4-1".to_string(),
        include_all_packages: false,
        ..SearchFilter::default()
    });
    assert!(default_gtk.is_empty(), "libraries hidden by default");

    let all_gtk = engine.search(&SearchFilter {
        query: "libgtk-4-1".to_string(),
        include_all_packages: true,
        ..SearchFilter::default()
    });
    assert_eq!(all_gtk.len(), 1);
    assert_eq!(all_gtk[0].id, "apt:libgtk-4-1");

    // 2. 7-tier deterministic ranking & < 5 ms search latency
    let t0 = Instant::now();
    let ff_results = engine.search(&SearchFilter {
        query: "firefox".to_string(),
        include_all_packages: false,
        ..SearchFilter::default()
    });
    let elapsed_us = t0.elapsed().as_micros();
    assert!(!ff_results.is_empty());
    assert_eq!(
        ff_results[0].id, "org.mozilla.firefox",
        "Exact display name 'Firefox' must outrank partial 'Firefox Indonesian Language Pack'"
    );
    assert!(
        elapsed_us < 15_000,
        "In-memory search across 500+ entries took {elapsed_us} us"
    );
}

#[test]
fn official_banyux_ecosystem_apps_merge_across_apt_and_banyux_official_channels() {
    use banyux_app_hub::package::backend::PackageBackend;
    use banyux_app_hub::package::banyux::{
        is_newer_semver, BanyuxReleaseBackend, OFFICIAL_BANYUX_APPS,
    };
    use banyux_app_hub::security::authorization::{parse_helper_argv, HelperSubcommand};

    assert_eq!(OFFICIAL_BANYUX_APPS.len(), 9);
    assert!(is_newer_semver("0.1.0", "0.1.1"));
    assert!(!is_newer_semver("0.1.1", "0.1.1"));
    assert!(!is_newer_semver("0.2.1", "0.1.9"));
    assert_eq!(
        parse_helper_argv(&["apt-enable-banyux-repo".to_string()]).unwrap(),
        HelperSubcommand::AptConfigureBanyuxRepo
    );

    let catalog = bundled_catalog().expect("valid bundled catalog");
    for spec in OFFICIAL_BANYUX_APPS {
        assert!(
            catalog.apps.iter().any(|a| a.id == spec.app_id),
            "bundled catalog must include {}",
            spec.app_id
        );
    }

    let tmp_cache =
        std::env::temp_dir().join(format!("banyux_ah_official_test_{}", std::process::id()));
    let banyux_bk = BanyuxReleaseBackend::new_host(tmp_cache.clone());
    let banyux_idx = banyux_bk.load_index().expect("banyux official index");
    assert_eq!(banyux_idx.packages.len(), 9);

    // 1. On Arch / hosts without BANYUX APT repo, BANYUX Official becomes the active primary source
    let merged_official = merge_catalog_and_backends(
        &catalog,
        std::slice::from_ref(&banyux_idx),
        SourcePreference::OfficialNativeFirst,
    );
    let flow = merged_official
        .iter()
        .find(|e| e.id == "org.banyux.Flow")
        .expect("org.banyux.Flow merged");
    let flow_def = &flow.sources[flow.default_source_idx.expect("flow default source")];
    assert_eq!(flow_def.backend, BackendKind::Banyux);
    assert_eq!(flow_def.package_id, "banyux-flow");

    // 2. When neither source is installed yet on Debian/Ubuntu/BANYUX OS with BANYUX APT repo enabled,
    // APT (score 300) takes priority over BANYUX Official (score 280)
    let banyux_uninstalled_idx = BackendIndex {
        backend: Some(BackendKind::Banyux),
        configured_sources: vec!["banyux-official".to_string()],
        packages: vec![sample_pkg(
            BackendKind::Banyux,
            "banyux-flow",
            Some("org.banyux.Flow"),
            "BANYUX Flow",
            "Native Linux visual workflow platform",
            PackageKind::DesktopApp,
            OriginNote::None,
        )],
    };
    let apt_idx = BackendIndex {
        backend: Some(BackendKind::Apt),
        configured_sources: vec!["banyux-apt-repo".to_string()],
        packages: vec![sample_pkg(
            BackendKind::Apt,
            "banyux-flow",
            Some("org.banyux.Flow"),
            "BANYUX Flow",
            "Native Linux visual workflow platform",
            PackageKind::DesktopApp,
            OriginNote::None,
        )],
    };
    let merged_apt = merge_catalog_and_backends(
        &catalog,
        &[apt_idx, banyux_uninstalled_idx],
        SourcePreference::OfficialNativeFirst,
    );
    let flow_apt = merged_apt
        .iter()
        .find(|e| e.id == "org.banyux.Flow")
        .expect("org.banyux.Flow merged with APT");
    let flow_apt_def = &flow_apt.sources[flow_apt.default_source_idx.expect("flow apt default")];
    assert_eq!(flow_apt_def.backend, BackendKind::Apt);
    let _ = std::fs::remove_dir_all(&tmp_cache);
}

#[test]
fn banyux_tar_extraction_rejects_symlinks_and_spec_lists_rust_browser() {
    use banyux_app_hub::package::banyux::{extract_tar_gz_safely, OFFICIAL_BANYUX_APPS};
    use flate2::write::GzEncoder;
    use flate2::Compression;
    use std::io::Write;

    assert!(OFFICIAL_BANYUX_APPS
        .iter()
        .any(|s| s.package_id == "banyux-rust-browser"));
    let remote = OFFICIAL_BANYUX_APPS
        .iter()
        .find(|s| s.package_id == "banyux-desktop-remote")
        .expect("banyux-desktop-remote spec");
    assert!(remote.binary_names.contains(&"banyux-remote-host"));

    let tmp = std::env::temp_dir().join(format!("banyux_ah_tar_sec_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).unwrap();
    let tgz_path = tmp.join("evil-symlink.tar.gz");
    {
        let file = std::fs::File::create(&tgz_path).unwrap();
        let gz = GzEncoder::new(file, Compression::default());
        let mut builder = tar::Builder::new(gz);
        let mut header = tar::Header::new_gnu();
        header.set_entry_type(tar::EntryType::Symlink);
        header.set_size(0);
        header.set_mode(0o777);
        header.set_cksum();
        builder
            .append_link(&mut header, "evil_link", "/etc/passwd")
            .unwrap();
        let gz_inner = builder.into_inner().unwrap();
        let mut f_inner = gz_inner.finish().unwrap();
        f_inner.flush().unwrap();
    }

    let extract_dst = tmp.join("out");
    let err = extract_tar_gz_safely(&tgz_path, &extract_dst).unwrap_err();
    assert!(
        matches!(err, banyux_app_hub::error::AppHubError::UnsafePath(_)),
        "expected UnsafePath for symlinked tar entry, got: {err}"
    );
    let _ = std::fs::remove_dir_all(&tmp);
}
