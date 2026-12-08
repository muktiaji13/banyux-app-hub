// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Mukutist

use banyux_app_hub::app::{parse_cli_args, AppPage, CliAction};
use banyux_app_hub::catalog::loader::bundled_catalog;
use banyux_app_hub::config::settings::SourcePreference;
use banyux_app_hub::package::backend::PackageBackend;
use banyux_app_hub::package::flatpak::FlatpakBackend;
use banyux_app_hub::package::pacman::PacmanBackend;
use banyux_app_hub::search::engine::{SearchEngine, SearchFilter};
use banyux_app_hub::search::merger::merge_catalog_and_backends;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Instant;

fn collect_rs_files(dir: &Path, out: &mut Vec<PathBuf>) {
    if let Ok(rd) = fs::read_dir(dir) {
        for ent in rd.flatten() {
            let p = ent.path();
            if p.is_dir() {
                collect_rs_files(&p, out);
            } else if p.extension().and_then(|e| e.to_str()) == Some("rs") {
                out.push(p);
            }
        }
    }
}

#[test]
fn static_security_audit_enforces_zero_unwrap_zero_expect_zero_shell_and_zero_home_paths() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let mut files = Vec::new();
    collect_rs_files(&root.join("src"), &mut files);
    assert!(!files.is_empty());

    for file in files {
        let text = fs::read_to_string(&file).unwrap();
        for (idx, line) in text.lines().enumerate() {
            let trimmed = line.trim();
            if trimmed.starts_with("//") {
                continue;
            }
            assert!(
                !trimmed.contains(".unwrap()"),
                "Forbidden .unwrap() in {}:{}",
                file.display(),
                idx + 1
            );
            assert!(
                !trimmed.contains(".expect("),
                "Forbidden .expect( in {}:{}",
                file.display(),
                idx + 1
            );
            assert!(
                !trimmed.contains("Command::new(\"sh\")")
                    && !trimmed.contains("Command::new(\"bash\")"),
                "Forbidden shell invocation in {}:{}",
                file.display(),
                idx + 1
            );
            assert!(
                !trimmed.contains("\"/home/"),
                "Forbidden hardcoded /home/ path in {}:{}",
                file.display(),
                idx + 1
            );
        }
    }
}

#[test]
fn cli_flags_and_status_json_contract_work_cleanly() {
    assert_eq!(
        parse_cli_args(&["--version".to_string()]),
        Ok(CliAction::PrintVersion)
    );
    assert_eq!(
        parse_cli_args(&["--doctor".to_string()]),
        Ok(CliAction::Doctor)
    );
    assert_eq!(
        parse_cli_args(&["--status-json".to_string()]),
        Ok(CliAction::StatusJson)
    );
    assert_eq!(
        parse_cli_args(&["--open-page".to_string(), "updates".to_string()]),
        Ok(CliAction::LaunchGui(AppPage::Updates))
    );
    assert!(parse_cli_args(&["--unknown-flag".to_string()]).is_err());

    let bin = env!("CARGO_BIN_EXE_banyux-app-hub");
    let ver_out = Command::new(bin).arg("--version").output().unwrap();
    assert!(ver_out.status.success());
    assert!(String::from_utf8_lossy(&ver_out.stdout).contains("banyux-app-hub"));

    let st_out = Command::new(bin).arg("--status-json").output().unwrap();
    assert!(st_out.status.success());
    let json: serde_json::Value =
        serde_json::from_slice(&st_out.stdout).expect("valid status json");
    assert_eq!(json["app_id"], "org.banyux.AppHub");
    assert!(json["backends"].is_array());
}

#[test]
fn empirical_celeron_n4020_catalog_index_search_and_memory_benchmarks() {
    let t_cat = Instant::now();
    let catalog = bundled_catalog().unwrap();
    let cat_us = t_cat.elapsed().as_micros();

    let tmp = std::env::temp_dir().join(format!("banyux_ah_bench_{}", std::process::id()));
    let _ = fs::remove_dir_all(&tmp);
    let mut indices = Vec::new();

    let fp = FlatpakBackend::new_host(tmp.clone());
    let fp_cold_ms = if fp.is_available() {
        let t = Instant::now();
        if let Ok(idx) = fp.load_index() {
            indices.push(idx);
        }
        t.elapsed().as_millis()
    } else {
        0
    };
    let fp_warm_ms = if fp.is_available() {
        let t = Instant::now();
        let _ = fp.load_index();
        t.elapsed().as_millis()
    } else {
        0
    };

    let pac = PacmanBackend::new_host(tmp.clone());
    let pac_cold_ms = if pac.is_available() {
        let t = Instant::now();
        if let Ok(idx) = pac.load_index() {
            indices.push(idx);
        }
        t.elapsed().as_millis()
    } else {
        0
    };
    let pac_warm_ms = if pac.is_available() {
        let t = Instant::now();
        let _ = pac.load_index();
        t.elapsed().as_millis()
    } else {
        0
    };

    let t_merge = Instant::now();
    let merged =
        merge_catalog_and_backends(&catalog, &indices, SourcePreference::OfficialNativeFirst);
    let merge_ms = t_merge.elapsed().as_millis();
    let total_entries = merged.len();

    let engine = SearchEngine::new(merged);
    let t_search = Instant::now();
    let hits = engine.search(&SearchFilter {
        query: "firefox".to_string(),
        include_all_packages: false,
        ..SearchFilter::default()
    });
    let search_us = t_search.elapsed().as_micros();
    assert!(!hits.is_empty());

    let status_txt = fs::read_to_string("/proc/self/status").unwrap_or_default();
    let vm_rss = status_txt
        .lines()
        .find(|l| l.starts_with("VmRSS:"))
        .unwrap_or("VmRSS: unknown");

    println!(
        "[BANYUX-BENCH] catalog_load={}us | flatpak_cold={}ms warm={}ms | pacman_cold={}ms warm={}ms | merged_entries={} merge={}ms | search_firefox={}us | {}",
        cat_us, fp_cold_ms, fp_warm_ms, pac_cold_ms, pac_warm_ms, total_entries, merge_ms, search_us, vm_rss
    );

    assert!(cat_us < 50_000, "catalog load must be < 50 ms");
    assert!(search_us < 50_000, "desktop search must be < 50 ms");
    let _ = fs::remove_dir_all(&tmp);
}
