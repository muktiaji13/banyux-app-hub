// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Mukutist

use banyux_app_hub::error::AppHubError;
use banyux_app_hub::package::apt::{deb_vercmp, parse_apt_status_fd_line, AptBackend};
use banyux_app_hub::package::backend::{CommandOutput, CommandRunner, PackageBackend};
use banyux_app_hub::package::model::{
    BackendMutation, CancelToken, InstallState, OriginNote, PackageKind, ProgressPhase,
};
use banyux_app_hub::package::pacman::{alpm_vercmp, build_pacman_direct_argv, PacmanBackend};
use flate2::write::GzEncoder;
use flate2::Compression;
use std::cmp::Ordering;
use std::ffi::OsString;
use std::fs;
use std::io::Write;
use std::path::Path;
use std::sync::{Arc, Mutex};

struct RecordedCall {
    program: String,
    args: Vec<String>,
}

struct MockRunner {
    calls: Mutex<Vec<RecordedCall>>,
    stream_lines: Vec<String>,
    exit_code: i32,
}

impl MockRunner {
    fn new(stream_lines: Vec<String>, exit_code: i32) -> Self {
        Self {
            calls: Mutex::new(Vec::new()),
            stream_lines,
            exit_code,
        }
    }

    fn recorded(&self) -> Vec<(String, Vec<String>)> {
        self.calls
            .lock()
            .unwrap()
            .iter()
            .map(|c| (c.program.clone(), c.args.clone()))
            .collect()
    }
}

impl CommandRunner for MockRunner {
    fn run_streaming(
        &self,
        program: &str,
        args: &[OsString],
        _cancel: &CancelToken,
        on_line: &mut dyn FnMut(&str),
    ) -> Result<CommandOutput, AppHubError> {
        self.calls.lock().unwrap().push(RecordedCall {
            program: program.to_string(),
            args: args
                .iter()
                .map(|a| a.to_string_lossy().into_owned())
                .collect(),
        });
        for line in &self.stream_lines {
            on_line(line);
        }
        Ok(CommandOutput {
            exit_code: Some(self.exit_code),
            stdout: self.stream_lines.join("\n"),
            stderr: String::new(),
        })
    }
}

#[test]
fn apt_sysroot_indexes_packages_detects_installed_updates_classifies_desktop_vs_libs_and_flags_ubuntu_snap_wrappers(
) {
    let tmp = std::env::temp_dir().join(format!("banyux_ah_apt_sysroot_{}", std::process::id()));
    let _ = fs::remove_dir_all(&tmp);
    let sysroot = tmp.join("root");
    let cache = tmp.join("cache");

    fs::create_dir_all(sysroot.join("etc")).unwrap();
    fs::create_dir_all(sysroot.join("usr/bin")).unwrap();
    fs::create_dir_all(sysroot.join("usr/share/applications")).unwrap();
    fs::create_dir_all(sysroot.join("var/lib/dpkg")).unwrap();
    fs::create_dir_all(sysroot.join("var/lib/apt/lists")).unwrap();

    fs::write(sysroot.join("etc/debian_version"), "trixie/sid\n").unwrap();
    fs::write(sysroot.join("usr/bin/apt-get"), "#!/bin/sh\n").unwrap();
    fs::write(sysroot.join("usr/bin/dpkg-query"), "#!/bin/sh\n").unwrap();

    fs::write(
        sysroot.join("usr/share/applications/vlc.desktop"),
        "[Desktop Entry]\nType=Application\nName=VLC media player\nExec=/usr/bin/vlc\nIcon=vlc\nCategories=AudioVideo;Player;\n",
    )
    .unwrap();

    let dpkg_status = "\
Package: vlc
Status: install ok installed
Section: video
Installed-Size: 14200
Version: 3.0.20-1ubuntu1
Description: multimedia player and streamer
 VLC is the VideoLAN project's media player.

Package: libgtk-4-1
Status: install ok installed
Section: libs
Installed-Size: 9800
Version: 4.14.2+ds-1ubuntu1
Description: GTK graphical user interface library
";
    fs::write(sysroot.join("var/lib/dpkg/status"), dpkg_status).unwrap();

    let apt_packages = "\
Package: vlc
Version: 3.0.21-1ubuntu1
Section: video
Installed-Size: 14350
Homepage: https://www.videolan.org/vlc/
Depends: libc6 (>= 2.38), libvlccore9
Description: multimedia player and streamer
 VLC plays MPEG, MPEG-2, MPEG-4, DivX, MOV, WMV, QuickTime, WebM, FLAC, MP3.

Package: libgtk-4-1
Version: 4.14.2+ds-1ubuntu1
Section: libs
Installed-Size: 9800
Description: GTK graphical user interface library

Package: firefox
Version: 1:1snap1-0ubuntu5
Section: web
Pre-Depends: snapd (>= 2.54.3)
Homepage: https://www.mozilla.org/firefox/
Description: Transitional package - firefox -> firefox snap
 This is a transitional dummy package. It can safely be removed.

Package: htop
Version: 3.3.0-4build1
Section: utils
Installed-Size: 412
Description: interactive processes viewer
";
    let gz_path = sysroot.join(
        "var/lib/apt/lists/archive.ubuntu.com_ubuntu_dists_noble_universe_binary-amd64_Packages.gz",
    );
    let mut enc = GzEncoder::new(Vec::new(), Compression::default());
    enc.write_all(apt_packages.as_bytes()).unwrap();
    fs::write(&gz_path, enc.finish().unwrap()).unwrap();

    let runner = Arc::new(MockRunner::new(Vec::new(), 0));
    let apt = AptBackend::with_sysroot(sysroot, cache, runner);
    assert!(apt.is_available());
    assert_eq!(
        deb_vercmp("3.0.21-1ubuntu1", "3.0.20-1ubuntu1"),
        Ordering::Greater
    );
    assert_eq!(deb_vercmp("1:1.0-1", "9.9-9"), Ordering::Greater);

    let idx = apt.load_index().expect("index ubuntu sysroot");
    assert_eq!(idx.packages.len(), 4);

    let vlc = idx.packages.iter().find(|p| p.package_id == "vlc").unwrap();
    assert_eq!(vlc.kind, PackageKind::DesktopApp);
    assert_eq!(vlc.origin_note, OriginNote::None);
    assert_eq!(
        vlc.install_state,
        InstallState::UpdateAvailable {
            installed: "3.0.20-1ubuntu1".to_string(),
            available: "3.0.21-1ubuntu1".to_string(),
        }
    );

    let gtk_lib = idx
        .packages
        .iter()
        .find(|p| p.package_id == "libgtk-4-1")
        .unwrap();
    assert_eq!(gtk_lib.kind, PackageKind::Library);
    assert_eq!(
        gtk_lib.install_state,
        InstallState::Installed {
            version: "4.14.2+ds-1ubuntu1".to_string(),
        }
    );

    let ff = idx
        .packages
        .iter()
        .find(|p| p.package_id == "firefox")
        .unwrap();
    assert_eq!(ff.origin_note, OriginNote::UbuntuSnapTransition);

    let htop = idx
        .packages
        .iter()
        .find(|p| p.package_id == "htop")
        .unwrap();
    assert_eq!(htop.kind, PackageKind::CliTool);

    let updates = apt.list_updates().expect("list updates");
    assert_eq!(updates.len(), 1);
    assert_eq!(updates[0].package_id, "vlc");

    // On this Arch Linux workstation, real host AptBackend must report unavailable
    if Path::new("/etc/arch-release").is_file() && !Path::new("/etc/debian_version").is_file() {
        let host_apt = AptBackend::new_host(tmp.join("host_cache"));
        assert!(
            !host_apt.is_available(),
            "AptBackend must report unavailable on Arch Linux host"
        );
    }

    let _ = fs::remove_dir_all(&tmp);
}

#[test]
fn apt_status_fd_parser_and_mutation_runner_emit_exact_progress_and_safe_argv() {
    let dl = parse_apt_status_fd_line("dlstatus:1:42.5000:Retrieving file 1 of 2")
        .expect("parse dlstatus");
    assert_eq!(dl.phase, ProgressPhase::Downloading);
    assert_eq!(dl.percent, Some(42.5));
    assert!(dl.can_cancel);

    let pm = parse_apt_status_fd_line("pmstatus:vlc:75.0000:Unpacking vlc (3.0.21-1)")
        .expect("parse pmstatus");
    assert_eq!(pm.phase, ProgressPhase::Installing);
    assert_eq!(pm.percent, Some(75.0));
    assert!(
        !pm.can_cancel,
        "dpkg commit phase must disable cancellation to prevent broken dpkg DB"
    );

    let tmp = std::env::temp_dir().join(format!("banyux_ah_apt_exec_{}", std::process::id()));
    let _ = fs::remove_dir_all(&tmp);
    let sysroot = tmp.join("root");
    fs::create_dir_all(sysroot.join("etc")).unwrap();
    fs::create_dir_all(sysroot.join("usr/bin")).unwrap();
    fs::write(sysroot.join("etc/debian_version"), "noble\n").unwrap();
    fs::write(sysroot.join("usr/bin/apt-get"), "").unwrap();
    fs::write(sysroot.join("usr/bin/dpkg-query"), "").unwrap();

    let lines = vec![
        r#"{"event":"phase","phase":"downloading","percent":30.0,"can_cancel":true,"detail":"Fetching vlc"}"#.to_string(),
        r#"{"event":"phase","phase":"installing","percent":85.0,"can_cancel":false,"detail":"Configuring vlc"}"#.to_string(),
    ];
    let runner = Arc::new(MockRunner::new(lines, 0));
    let apt = AptBackend::with_sysroot(sysroot, tmp.join("cache"), runner.clone());

    let mut seen = Vec::new();
    let cancel = CancelToken::new();
    apt.execute_mutation(
        BackendMutation::Install {
            package_id: "vlc".to_string(),
            remote: None,
            user_scope: false,
        },
        &cancel,
        &mut |u| seen.push(u),
    )
    .expect("execute apt install via mock helper");

    assert!(seen
        .iter()
        .any(|u| u.phase == ProgressPhase::Downloading && u.percent == Some(30.0)));
    assert!(seen
        .iter()
        .any(|u| u.phase == ProgressPhase::Installing && !u.can_cancel));

    let calls = runner.recorded();
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].0, "pkexec");
    assert!(calls[0]
        .1
        .iter()
        .any(|a| a.ends_with("banyux-apphub-helper")));
    assert!(calls[0].1.contains(&"apt-install".to_string()));
    assert!(calls[0].1.contains(&"vlc".to_string()));
    assert!(!calls[0]
        .1
        .iter()
        .any(|a| a == "sh" || a == "bash" || a == "-c"));

    let _ = fs::remove_dir_all(&tmp);
}

#[test]
fn pacman_sysroot_parses_gzip_tar_sync_dbs_local_files_updates_and_prevents_partial_upgrade_flags()
{
    let tmp = std::env::temp_dir().join(format!("banyux_ah_pac_sysroot_{}", std::process::id()));
    let _ = fs::remove_dir_all(&tmp);
    let sysroot = tmp.join("root");
    fs::create_dir_all(sysroot.join("etc")).unwrap();
    fs::create_dir_all(sysroot.join("usr/bin")).unwrap();
    fs::create_dir_all(sysroot.join("var/lib/pacman/sync")).unwrap();
    fs::create_dir_all(sysroot.join("var/lib/pacman/local/vlc-3.0.20-1")).unwrap();

    fs::write(sysroot.join("etc/arch-release"), "").unwrap();
    fs::write(sysroot.join("usr/bin/pacman"), "").unwrap();

    fs::write(
        sysroot.join("var/lib/pacman/local/vlc-3.0.20-1/desc"),
        "%NAME%\nvlc\n\n%VERSION%\n3.0.20-1\n\n%DESC%\nMulti-platform MPEG, VCD/DVD, and DivX player\n\n%URL%\nhttps://www.videolan.org/vlc/\n\n%LICENSE%\nGPL-2.0-or-later\n\n%SIZE%\n62500000\n",
    )
    .unwrap();
    fs::write(
        sysroot.join("var/lib/pacman/local/vlc-3.0.20-1/files"),
        "%FILES%\nusr/\nusr/bin/\nusr/bin/vlc\nusr/share/applications/vlc.desktop\n",
    )
    .unwrap();

    // Build real .tar.gz sync database extra.db
    let mut tar_buf = Vec::new();
    {
        let enc = GzEncoder::new(&mut tar_buf, Compression::default());
        let mut tar_builder = tar::Builder::new(enc);

        let vlc_desc = b"%NAME%\nvlc\n\n%VERSION%\n3.0.21-2\n\n%DESC%\nMulti-platform MPEG, VCD/DVD, and DivX player\n\n%URL%\nhttps://www.videolan.org/vlc/\n\n%LICENSE%\nGPL-2.0-or-later\n\n%CSIZE%\n14000000\n\n%ISIZE%\n63000000\n\n%DEPENDS%\nffmpeg\nqt5-base\n";
        let mut h1 = tar::Header::new_gnu();
        h1.set_size(vlc_desc.len() as u64);
        h1.set_mode(0o644);
        h1.set_cksum();
        tar_builder
            .append_data(&mut h1, "vlc-3.0.21-2/desc", &vlc_desc[..])
            .unwrap();

        let zstd_desc = b"%NAME%\nzstd\n\n%VERSION%\n1.5.6-1\n\n%DESC%\nZstandard - Fast real-time compression algorithm\n";
        let mut h2 = tar::Header::new_gnu();
        h2.set_size(zstd_desc.len() as u64);
        h2.set_mode(0o644);
        h2.set_cksum();
        tar_builder
            .append_data(&mut h2, "zstd-1.5.6-1/desc", &zstd_desc[..])
            .unwrap();

        let enc = tar_builder.into_inner().unwrap();
        enc.finish().unwrap();
    }
    fs::write(sysroot.join("var/lib/pacman/sync/extra.db"), tar_buf).unwrap();

    assert_eq!(alpm_vercmp("1:3.0.21-1", "3.0.20-9"), Ordering::Greater);
    assert_eq!(alpm_vercmp("3.0.21-2", "3.0.20-1"), Ordering::Greater);

    let runner = Arc::new(MockRunner::new(Vec::new(), 0));
    let pac = PacmanBackend::with_sysroot(sysroot, tmp.join("cache"), runner.clone());
    assert!(pac.is_available());

    let idx = pac.load_index().expect("index pacman sysroot");
    let vlc = idx.packages.iter().find(|p| p.package_id == "vlc").unwrap();
    assert_eq!(vlc.kind, PackageKind::DesktopApp);
    assert_eq!(
        vlc.install_state,
        InstallState::UpdateAvailable {
            installed: "3.0.20-1".to_string(),
            available: "3.0.21-2".to_string(),
        }
    );

    let updates = pac.list_updates().expect("pacman updates");
    assert_eq!(updates.len(), 1);
    assert_eq!(updates[0].package_id, "vlc");

    // Verify helper direct pacman argv never contains -Sy <pkg> partial upgrade or -Rdd/-Rns
    let install_argv = build_pacman_direct_argv("pacman-install", Some("vlc"));
    assert_eq!(
        install_argv,
        vec!["-S", "--noconfirm", "--needed", "--", "vlc"]
    );
    assert!(!install_argv.iter().any(|a| a.contains("Sy")));

    let remove_argv = build_pacman_direct_argv("pacman-remove", Some("vlc"));
    assert_eq!(remove_argv, vec!["-R", "--noconfirm", "--", "vlc"]);
    assert!(!remove_argv
        .iter()
        .any(|a| a.contains("Rdd") || a.contains("Rns")));

    let upg_argv = build_pacman_direct_argv("pacman-sync-upgrade", None);
    assert_eq!(upg_argv, vec!["-Syu", "--noconfirm"]);

    let _ = fs::remove_dir_all(&tmp);
}

#[test]
fn live_arch_host_pacman_backend_reads_real_installed_and_sync_packages_without_root() {
    if !Path::new("/etc/arch-release").is_file() || !Path::new("/var/lib/pacman/local").is_dir() {
        return;
    }
    let tmp = std::env::temp_dir().join(format!("banyux_ah_live_pac_{}", std::process::id()));
    let _ = fs::remove_dir_all(&tmp);
    let pac = PacmanBackend::new_host(tmp.clone());
    assert!(pac.is_available());

    let installed = pac
        .list_installed()
        .expect("read live arch installed packages");
    assert!(
        installed.len() > 50,
        "expected > 50 installed packages on live Arch host, got {}",
        installed.len()
    );
    let _ = fs::remove_dir_all(&tmp);
}
