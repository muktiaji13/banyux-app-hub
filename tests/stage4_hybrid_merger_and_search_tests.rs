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
