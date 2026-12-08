// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Mukutist

use std::fs;
use std::path::PathBuf;
use std::process::Command;

const REQUIRED_ICON_SIZES: [u32; 8] = [16, 24, 32, 48, 64, 128, 256, 512];

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

#[test]
fn documentation_icons_polkit_pkgbuild_and_desktop_metadata_are_complete_and_valid() {
    let root = repo_root();

    for rel in [
        "README.md",
        "SECURITY.md",
        "LICENSE",
        "docs/architecture.md",
        "docs/catalog-schema.md",
        "docs/package-backends.md",
        "docs/security.md",
        "docs/installation-flow.md",
        "docs/offline-behavior.md",
        "docs/resource-budget.md",
        "docs/roadmap.md",
        "packaging/release/INSTALL.md",
        "packaging/polkit/org.banyux.AppHub.policy",
        "packaging/arch/PKGBUILD",
        "packaging/debian/control",
        "packaging/debian/copyright",
        "data/org.banyux.AppHub.desktop",
        "data/icons/hicolor/scalable/apps/org.banyux.AppHub.svg",
        "scripts/install.sh",
        "scripts/uninstall.sh",
        "scripts/build-deb.sh",
        "scripts/build-release-assets.sh",
        ".github/workflows/release.yml",
    ] {
        let p = root.join(rel);
        assert!(
            p.is_file() && fs::metadata(&p).unwrap().len() > 40,
            "Required deliverable '{rel}' is missing or empty"
        );
    }

    let readme = fs::read_to_string(root.join("README.md")).unwrap();
    assert!(
        readme.contains("# ⚠️ REQUIREMENTS"),
        "README.md must start with prominent # ⚠️ REQUIREMENTS section"
    );
    assert!(
        readme.contains("# 📦 TUTORIAL PASANG"),
        "README.md must include prominent # 📦 TUTORIAL PASANG section"
    );

    for sz in REQUIRED_ICON_SIZES {
        let icon_p = root.join(format!(
            "data/icons/hicolor/{sz}x{sz}/apps/org.banyux.AppHub.png"
        ));
        assert!(icon_p.is_file(), "missing {sz}x{sz} PNG icon");
        let bytes = fs::read(&icon_p).unwrap();
        assert_eq!(&bytes[0..8], b"\x89PNG\r\n\x1a\n", "invalid PNG magic");
    }

    let policy_txt =
        fs::read_to_string(root.join("packaging/polkit/org.banyux.AppHub.policy")).unwrap();
    assert!(policy_txt.contains("org.banyux.AppHub.manage-packages"));
    assert!(policy_txt.contains("/usr/libexec/banyux-apphub-helper"));
    assert!(policy_txt.contains("<allow_active>auth_admin_keep</allow_active>"));

    let desktop_path = root.join("data/org.banyux.AppHub.desktop");
    if Command::new("desktop-file-validate")
        .arg("--version")
        .output()
        .is_ok()
    {
        let dfv = Command::new("desktop-file-validate")
            .arg(&desktop_path)
            .output()
            .unwrap();
        assert!(
            dfv.status.success(),
            "desktop-file-validate failed:\n{}",
            String::from_utf8_lossy(&dfv.stderr)
        );
    }
}

#[test]
fn release_deb_tarball_installer_zero_gtk_helper_and_control_center_status_contract_work() {
    if std::env::consts::ARCH != "x86_64" {
        return;
    }
    let root = repo_root();
    let tmp = std::env::temp_dir().join(format!("banyux_ah_stage7_{}", std::process::id()));
    let _ = fs::remove_dir_all(&tmp);
    let out_dir = tmp.join("release-assets");
    fs::create_dir_all(&out_dir).unwrap();

    let build_out = Command::new("bash")
        .arg(root.join("scripts/build-release-assets.sh"))
        .arg("--out-dir")
        .arg(&out_dir)
        .output()
        .expect("run scripts/build-release-assets.sh");
    assert!(
        build_out.status.success(),
        "build-release-assets.sh failed:\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&build_out.stdout),
        String::from_utf8_lossy(&build_out.stderr)
    );

    let ver = env!("CARGO_PKG_VERSION");
    let deb = out_dir.join(format!("banyux-app-hub_{ver}_amd64.deb"));
    let tar = out_dir.join("banyux-app-hub-linux-amd64.tar.gz");
    let inst_sh = out_dir.join("install.sh");
    let inst_md = out_dir.join("INSTALL.md");
    let sums = out_dir.join("SHA256SUMS");
    for f in [&deb, &tar, &inst_sh, &inst_md, &sums] {
        assert!(f.is_file(), "missing asset {}", f.display());
    }

    let sha_chk = Command::new("sha256sum")
        .current_dir(&out_dir)
        .arg("-c")
        .arg("SHA256SUMS")
        .output()
        .unwrap();
    assert!(sha_chk.status.success(), "SHA256SUMS verification failed");

    // Unpack .deb and audit contents, helper GTK isolation, and zero /home/ path leakage
    let unpack = tmp.join("deb_unpack");
    let data_dir = unpack.join("data");
    fs::create_dir_all(&data_dir).unwrap();
    assert!(Command::new("ar")
        .current_dir(&unpack)
        .arg("x")
        .arg(&deb)
        .status()
        .unwrap()
        .success());
    let data_member = fs::read_dir(&unpack)
        .unwrap()
        .flatten()
        .map(|e| e.path())
        .find(|p| {
            p.file_name()
                .and_then(|s| s.to_str())
                .is_some_and(|n| n.starts_with("data.tar."))
        })
        .expect("find data.tar.* in .deb");
    assert!(Command::new("tar")
        .arg("-xf")
        .arg(&data_member)
        .arg("-C")
        .arg(&data_dir)
        .status()
        .unwrap()
        .success());

    let gui_bin = data_dir.join("usr/bin/banyux-app-hub");
    let helper_bin = data_dir.join("usr/libexec/banyux-apphub-helper");
    assert!(gui_bin.is_file());
    assert!(helper_bin.is_file());
    assert!(data_dir
        .join("usr/share/banyux-app-hub/catalog/apps.json")
        .is_file());
    assert!(data_dir
        .join("usr/share/polkit-1/actions/org.banyux.AppHub.policy")
        .is_file());
    assert!(data_dir
        .join("usr/share/applications/org.banyux.AppHub.desktop")
        .is_file());

    // Helper must NOT dynamically link libgtk-4 or libadwaita-1
    let readelf_out = Command::new("readelf")
        .arg("-d")
        .arg(&helper_bin)
        .output()
        .unwrap();
    let dyn_txt = String::from_utf8_lossy(&readelf_out.stdout);
    assert!(
        !dyn_txt.contains("libgtk-4") && !dyn_txt.contains("libadwaita"),
        "Privileged Polkit helper must NOT link GTK4 or libadwaita:\n{dyn_txt}"
    );

    if Command::new("strings").arg("--version").output().is_ok() {
        for elf in [&gui_bin, &helper_bin] {
            let st = Command::new("strings").arg(elf).output().unwrap();
            assert!(
                !String::from_utf8_lossy(&st.stdout).contains("/home/"),
                "Binary {} leaked developer /home/ path",
                elf.display()
            );
        }
    }

    // Verify prefix install & safe uninstall preserving user settings
    let prefix = tmp.join("prefix_usr");
    let cfg_dir = tmp.join("user_cfg/banyux-app-hub");
    fs::create_dir_all(&cfg_dir).unwrap();
    fs::write(cfg_dir.join("settings.toml"), "schema_version = 1\n").unwrap();

    let inst_res = Command::new("bash")
        .arg(root.join("scripts/install.sh"))
        .arg("--prefix")
        .arg(&prefix)
        .output()
        .unwrap();
    assert!(
        inst_res.status.success(),
        "install.sh failed: {}",
        String::from_utf8_lossy(&inst_res.stderr)
    );
    assert!(prefix.join("bin/banyux-app-hub").is_file());

    let status_out = Command::new(prefix.join("bin/banyux-app-hub"))
        .arg("--status-json")
        .output()
        .unwrap();
    assert!(status_out.status.success());
    let parsed: serde_json::Value = serde_json::from_slice(&status_out.stdout).unwrap();
    assert_eq!(parsed["app_id"], "org.banyux.AppHub");
    assert_eq!(parsed["installed"], true);

    let uninst_res = Command::new("bash")
        .arg(root.join("scripts/uninstall.sh"))
        .arg("--prefix")
        .arg(&prefix)
        .output()
        .unwrap();
    assert!(uninst_res.status.success());
    assert!(!prefix.join("bin/banyux-app-hub").exists());
    assert!(
        cfg_dir.join("settings.toml").is_file(),
        "uninstall must preserve user settings.toml"
    );

    let _ = fs::remove_dir_all(&tmp);
}
