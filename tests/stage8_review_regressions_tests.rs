// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Mukutist

use banyux_app_hub::app::{extract_open_page_from_args, render_status_json, AppPage};
use banyux_app_hub::catalog::cache::VersionedCacheStore;
use banyux_app_hub::catalog::loader::{fetch_and_cache_public_catalog, REMOTE_CATALOG_CACHE_FILE};
use banyux_app_hub::config::fs_safe::write_atomic_nofollow;
use banyux_app_hub::config::settings::SettingsStore;
use banyux_app_hub::error::AppHubError;
use banyux_app_hub::package::apt::AptBackend;
use banyux_app_hub::package::backend::{
    classify_helper_exit, run_helper_managed_subprocess, CommandOutput, CommandRunner,
    HelperJsonEvent, HelperStreamKind, PackageBackend, SystemCommandRunner,
};
use banyux_app_hub::package::flatpak::parse_appstream_xml_reader;
use banyux_app_hub::package::manager::OperationManager;
use banyux_app_hub::package::model::{
    BackendIndex, BackendKind, BackendMutation, BackendStatus, CancelToken, MutationOutcome,
    OriginNote, PackageDetails, PackageRecord, PackageUpdate, ProgressPhase, ProgressUpdate,
};
use banyux_app_hub::package::operation::OperationStatus;
use banyux_app_hub::package::pacman::PacmanBackend;
use banyux_app_hub::ui::plan_update_all_mutations;
use std::ffi::OsString;
use std::fs;
use std::io::Cursor;
use std::os::unix::fs::{symlink, PermissionsExt};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

fn temp_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("banyux_ah_s8_{tag}_{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create stage8 temp dir");
    dir
}

fn setup_min_debian_sysroot(root: &Path) {
    fs::create_dir_all(root.join("etc")).unwrap();
    fs::create_dir_all(root.join("usr/bin")).unwrap();
    fs::create_dir_all(root.join("usr/share/applications")).unwrap();
    fs::create_dir_all(root.join("var/lib/dpkg")).unwrap();
    fs::create_dir_all(root.join("var/lib/apt/lists")).unwrap();
    fs::write(root.join("etc/debian_version"), "13.0\n").unwrap();
    fs::write(root.join("usr/bin/apt-get"), "").unwrap();
    fs::write(root.join("usr/bin/dpkg-query"), "").unwrap();
}

fn setup_min_arch_sysroot(root: &Path) {
    fs::create_dir_all(root.join("etc")).unwrap();
    fs::create_dir_all(root.join("usr/bin")).unwrap();
    fs::create_dir_all(root.join("usr/share/applications")).unwrap();
    fs::create_dir_all(root.join("var/lib/pacman/local")).unwrap();
    fs::create_dir_all(root.join("var/lib/pacman/sync")).unwrap();
    fs::write(root.join("etc/arch-release"), "").unwrap();
    fs::write(root.join("usr/bin/pacman"), "").unwrap();
}

#[test]
fn c1_system_command_runner_preserves_exit_zero_and_sends_stdin_cancel() {
    let runner = SystemCommandRunner;

    // 1. If cancel is requested just as the child exits 0, truth (exit 0 = completed) must win.
    let late_cancel = CancelToken::new();
    let late_cancel_cb = late_cancel.clone();
    let args_ok = vec![
        OsString::from("-c"),
        OsString::from(
            "import os, sys; sys.stdout.write('COMMIT_DONE'); sys.stdout.flush(); os._exit(0)",
        ),
    ];
    let res_ok = runner.run_streaming("python3", &args_ok, &late_cancel, &mut |line| {
        if line.contains("COMMIT_DONE") {
            late_cancel_cb.request_cancel();
        }
    });
    assert!(
        res_ok.is_ok(),
        "child that already exited 0 must not be misreported as Cancelled: {res_ok:?}"
    );
    assert_eq!(res_ok.unwrap().exit_code, Some(0));

    // 2. Simulating setuid pkexec where unprivileged SIGTERM is ignored (EPERM),
    // cancellation must still abort via piped stdin "CANCEL\n".
    let stdin_cancel = CancelToken::new();
    let stdin_cancel_cb = stdin_cancel.clone();
    let py_script = concat!(
        "import signal, sys, select\n",
        "signal.signal(signal.SIGTERM, signal.SIG_IGN)\n",
        "print('DOWNLOADING', flush=True)\n",
        "r, _, _ = select.select([sys.stdin], [], [], 1.5)\n",
        "if r and 'CANCEL' in sys.stdin.readline():\n",
        "    sys.exit(130)\n",
        "sys.exit(0)\n"
    );
    let args_cancel = vec![OsString::from("-c"), OsString::from(py_script)];
    let t0 = Instant::now();
    let res_cancel = runner.run_streaming("python3", &args_cancel, &stdin_cancel, &mut |line| {
        if line.contains("DOWNLOADING") {
            stdin_cancel_cb.request_cancel();
        }
    });
    assert_eq!(
        res_cancel.expect_err("must cancel via stdin control line"),
        AppHubError::Cancelled
    );
    assert!(
        t0.elapsed() < Duration::from_millis(700),
        "stdin CANCEL should stop helper promptly without waiting out 1.5s timeout"
    );
}

struct RedirectToPythonRunner {
    script: String,
}

impl CommandRunner for RedirectToPythonRunner {
    fn run_streaming(
        &self,
        _program: &str,
        _args: &[OsString],
        cancel: &CancelToken,
        on_line: &mut dyn FnMut(&str),
    ) -> Result<CommandOutput, AppHubError> {
        let py_args = vec![OsString::from("-c"), OsString::from(self.script.as_str())];
        SystemCommandRunner.run_streaming("python3", &py_args, cancel, on_line)
    }
}

#[test]
fn c2_commit_phase_atomically_blocks_in_flight_cancellation_race() {
    let dir = temp_dir("c2_race");
    let sysroot = dir.join("sysroot");
    setup_min_debian_sysroot(&sysroot);
    fs::write(sysroot.join("var/lib/dpkg/status"), "").unwrap();

    // Child immediately enters dpkg commit (pmstatus -> can_cancel: false) and takes 180ms to commit.
    // Even if a racing caller invokes request_cancel() right as pmstatus is processed,
    // SystemCommandRunner must NOT SIGTERM or send CANCEL once commit has started.
    let py_commit = concat!(
        "import sys, time\n",
        "print('pmstatus:vlc:25.0000:Unpacking vlc (3.0.21-1)', flush=True)\n",
        "time.sleep(0.18)\n",
        "print('pmstatus:vlc:100.0000:Installed vlc', flush=True)\n",
        "sys.exit(0)\n"
    );
    let apt = AptBackend::with_sysroot(
        sysroot,
        dir.join("cache"),
        Arc::new(RedirectToPythonRunner {
            script: py_commit.to_string(),
        }),
    );

    let cancel = CancelToken::new();
    let cancel_racer = cancel.clone();
    let mut saw_commit = false;
    let outcome = apt.execute_mutation(
        BackendMutation::Install {
            package_id: "vlc".to_string(),
            remote: None,
            user_scope: false,
        },
        &cancel,
        &mut |upd| {
            if !upd.can_cancel && !saw_commit {
                saw_commit = true;
                // Simulate the exact lock-drop race where cancel() passed the snapshot check
                // a microsecond earlier and calls request_cancel() as commit starts:
                cancel_racer.request_cancel();
            }
        },
    );

    assert!(saw_commit, "must observe non-cancellable commit phase");
    assert!(
        outcome.is_ok(),
        "once commit phase starts, racing cancellation must NEVER kill dpkg or fail the transaction: {outcome:?}"
    );
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn i1_apt_offline_installed_pre_depends_snap_transition_and_non_utf8_stanzas() {
    let dir = temp_dir("i1_apt");

    // Part A: Offline installed-only dpkg/status with Pre-Depends: snapd (no apt lists)
    let sysroot_a = dir.join("sysroot_a");
    setup_min_debian_sysroot(&sysroot_a);
    fs::write(
        sysroot_a.join("var/lib/dpkg/status"),
        concat!(
            "Package: firefox\n",
            "Status: install ok installed\n",
            "Section: web\n",
            "Installed-Size: 72\n",
            "Version: 1:1snap1-0ubuntu5\n",
            "Pre-Depends: snapd\n",
            "Depends: libc6\n",
            "Description: Mozilla Open Source Web Browser\n",
            " Standard browser wrapper package.\n\n"
        ),
    )
    .unwrap();
    let apt_a = AptBackend::with_sysroot(
        sysroot_a,
        dir.join("cache_a"),
        Arc::new(SystemCommandRunner),
    );
    let idx_a = apt_a.load_index().expect("load offline dpkg index");
    let ff = idx_a
        .packages
        .iter()
        .find(|p| p.package_id == "firefox")
        .expect("firefox present in offline dpkg index");
    assert_eq!(
        ff.origin_note,
        OriginNote::UbuntuSnapTransition,
        "installed-local fallback must inspect Pre-Depends and flag UbuntuSnapTransition"
    );

    // Part B: Non-UTF-8 Latin-1 byte inside Maintainer must not truncate subsequent stanzas
    let sysroot_b = dir.join("sysroot_b");
    setup_min_debian_sysroot(&sysroot_b);
    fs::write(sysroot_b.join("var/lib/dpkg/status"), "").unwrap();
    let mut raw_packages: Vec<u8> = Vec::new();
    raw_packages
        .extend_from_slice(b"Package: alpha-tool\nVersion: 1.0-1\nSection: utils\nMaintainer: Ren");
    raw_packages.push(0xe9); // ISO-8859-1 'é' (invalid UTF-8)
    raw_packages
        .extend_from_slice(b" <rene@example.org>\nDescription: Alpha utility\n First package.\n\n");
    raw_packages.extend_from_slice(
        b"Package: bravo-player\nVersion: 2.3-1\nSection: video\nDescription: Bravo video player\n Second package after Latin-1 line.\n\n",
    );
    fs::write(
        sysroot_b.join("var/lib/apt/lists/noble_main_binary-amd64_Packages"),
        &raw_packages,
    )
    .unwrap();

    let apt_b = AptBackend::with_sysroot(
        sysroot_b,
        dir.join("cache_b"),
        Arc::new(SystemCommandRunner),
    );
    let idx_b = apt_b.load_index().expect("load index with Latin-1 byte");
    assert!(
        idx_b
            .packages
            .iter()
            .any(|p| p.package_id == "bravo-player"),
        "non-UTF-8 byte in an earlier stanza must not drop subsequent packages"
    );

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn i2_apt_backend_streams_lz4_packages_via_apt_helper() {
    let dir = temp_dir("i2_lz4");
    let sysroot = dir.join("sysroot");
    setup_min_debian_sysroot(&sysroot);
    fs::write(sysroot.join("var/lib/dpkg/status"), "").unwrap();

    let apt_helper_dir = sysroot.join("usr/lib/apt");
    fs::create_dir_all(&apt_helper_dir).unwrap();
    let apt_helper = apt_helper_dir.join("apt-helper");
    fs::write(
        &apt_helper,
        "#!/usr/bin/python3\nimport sys\nif len(sys.argv) >= 3 and sys.argv[1] == 'cat-file':\n    with open(sys.argv[-1], 'rb') as f:\n        sys.stdout.buffer.write(f.read())\n",
    )
    .unwrap();
    fs::set_permissions(&apt_helper, fs::Permissions::from_mode(0o755)).unwrap();

    let lz4_list = sysroot.join(
        "var/lib/apt/lists/archive.ubuntu.com_ubuntu_dists_noble_main_binary-amd64_Packages.lz4",
    );
    fs::write(
        &lz4_list,
        concat!(
            "Package: htop\n",
            "Version: 3.3.0-4build1\n",
            "Section: utils\n",
            "Description: interactive processes viewer\n",
            " Htop terminal monitor.\n\n"
        ),
    )
    .unwrap();

    let apt = AptBackend::with_sysroot(sysroot, dir.join("cache"), Arc::new(SystemCommandRunner));
    let idx = apt.load_index().expect("load lz4 apt lists via apt-helper");
    assert!(
        idx.packages.iter().any(|p| p.package_id == "htop"),
        "AptBackend must index *_Packages.lz4 using usr/lib/apt/apt-helper cat-file"
    );

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn i3_helper_binary_uses_dedicated_apt_status_fd_3() {
    let helper_bin = env!("CARGO_BIN_EXE_banyux-apphub-helper");
    let bytes = fs::read(helper_bin).expect("read compiled banyux-apphub-helper binary");
    let lossy = String::from_utf8_lossy(&bytes);
    assert!(
        lossy.contains("APT::Status-Fd=3"),
        "banyux-apphub-helper must isolate APT status stream on dedicated fd 3 (APT::Status-Fd=3)"
    );
    assert!(
        !lossy.contains("APT::Status-Fd=1"),
        "banyux-apphub-helper must not multiplex APT::Status-Fd onto stdout fd 1"
    );

    // Verify dedicated fd 3 parses pmstatus cleanly even when stdout writes partial non-newline bytes,
    // AND ignores stdin "CANCEL\n" once pmstatus (can_cancel=false) has entered commit!
    let py_fd3 = concat!(
        "import os, sys, time\n",
        "sys.stdout.write('Partial stdout prefix without newline...')\n",
        "sys.stdout.flush()\n",
        "os.write(3, b'pmstatus:vlc:55.0000:Unpacking vlc\\n')\n",
        "time.sleep(0.15)\n",
        "sys.stdout.write(' done\\n')\n",
        "sys.stdout.flush()\n",
        "sys.exit(0)\n"
    );
    let mut events = Vec::new();
    // Delay sending CANCEL slightly via a reader pipe after pmstatus has arrived
    let (pipe_r, mut pipe_w) = {
        let mut fds = [-1i32; 2];
        assert_eq!(unsafe { libc::pipe(fds.as_mut_ptr()) }, 0);
        use std::os::unix::io::FromRawFd;
        unsafe {
            (
                std::io::BufReader::new(fs::File::from_raw_fd(fds[0])),
                fs::File::from_raw_fd(fds[1]),
            )
        }
    };
    let mut sent_post_commit_cancel = false;
    let code = run_helper_managed_subprocess(
        "python3",
        &["-c".to_string(), py_fd3.to_string()],
        HelperStreamKind::AptStatusFd3,
        Some(pipe_r),
        &mut |evt| {
            if matches!(
                evt,
                HelperJsonEvent::Phase {
                    can_cancel: false,
                    ..
                }
            ) && !sent_post_commit_cancel
            {
                use std::io::Write;
                sent_post_commit_cancel = true;
                let _ = pipe_w.write_all(b"CANCEL\n");
                let _ = pipe_w.flush();
            }
            events.push(evt);
        },
    )
    .expect("run fd3 subprocess");
    assert!(
        sent_post_commit_cancel,
        "must send CANCEL during active commit"
    );
    assert_eq!(
        code, 0,
        "post-commit CANCEL must be ignored so child exits 0"
    );
    assert!(
        events.iter().any(|e| matches!(
            e,
            HelperJsonEvent::Phase {
                phase: ProgressPhase::Installing,
                can_cancel: false,
                ..
            }
        )),
        "fd 3 pmstatus must parse cleanly despite partial stdout write: {events:?}"
    );
}

struct RecordingMockRunner {
    calls: Mutex<Vec<(String, Vec<OsString>)>>,
    lines_to_emit: Vec<String>,
}

impl RecordingMockRunner {
    fn new(lines_to_emit: Vec<&str>) -> Self {
        Self {
            calls: Mutex::new(Vec::new()),
            lines_to_emit: lines_to_emit.into_iter().map(str::to_string).collect(),
        }
    }
}

impl CommandRunner for RecordingMockRunner {
    fn run_streaming(
        &self,
        program: &str,
        args: &[OsString],
        _cancel: &CancelToken,
        on_line: &mut dyn FnMut(&str),
    ) -> Result<CommandOutput, AppHubError> {
        self.calls
            .lock()
            .unwrap()
            .push((program.to_string(), args.to_vec()));
        for l in &self.lines_to_emit {
            on_line(l);
        }
        Ok(CommandOutput {
            exit_code: Some(0),
            stdout: self.lines_to_emit.join("\n"),
            stderr: String::new(),
        })
    }
}

#[test]
fn i4_backend_mutations_preserve_remote_catalog_cache_and_clear_all_rejects_symlink_dir() {
    let dir = temp_dir("i4_cache");
    let sysroot = dir.join("sysroot");
    setup_min_arch_sysroot(&sysroot);

    let cache_dir = dir.join("cache");
    let store = VersionedCacheStore::new(cache_dir.clone());
    write_atomic_nofollow(&cache_dir, REMOTE_CATALOG_CACHE_FILE, b"{}", 0o600).unwrap();
    store
        .write_entry("apt_index_v1.json", "fp_apt", &123u32)
        .unwrap();
    store
        .write_entry("pacman_index_v1.json", "fp_pac", &456u32)
        .unwrap();

    let pac = PacmanBackend::with_sysroot(
        sysroot,
        cache_dir.clone(),
        Arc::new(RecordingMockRunner::new(vec![])),
    );
    pac.execute_mutation(
        BackendMutation::Install {
            package_id: "htop".to_string(),
            remote: None,
            user_scope: false,
        },
        &CancelToken::new(),
        &mut |_| {},
    )
    .expect("pacman install mock");

    assert!(
        cache_dir.join(REMOTE_CATALOG_CACHE_FILE).is_file(),
        "Pacman mutation must not delete remote_catalog_v1.json"
    );
    assert!(
        cache_dir.join("apt_index_v1.json").is_file(),
        "Pacman mutation must not delete sibling backend cache"
    );
    assert!(
        !cache_dir.join("pacman_index_v1.json").exists(),
        "Pacman mutation must invalidate its own pacman_index_v1.json cache"
    );

    // Symlinked cache directory must be rejected by clear_all() without unlinking target files
    let victim = dir.join("victim");
    fs::create_dir_all(&victim).unwrap();
    let victim_file = victim.join("precious.txt");
    fs::write(&victim_file, "do-not-delete").unwrap();
    let symlink_cache = dir.join("symlink_cache");
    symlink(&victim, &symlink_cache).unwrap();

    let bad_store = VersionedCacheStore::new(symlink_cache);
    let res = bad_store.clear_all();
    assert!(
        matches!(res, Err(AppHubError::UnsafePath(_))),
        "clear_all() must refuse symlink cache_dir with UnsafePath: {res:?}"
    );
    assert!(
        victim_file.is_file(),
        "clear_all() must NEVER delete files inside a symlinked target directory"
    );

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn i5_appstream_xml_ignores_release_descriptions_and_preserves_inline_markup_text() {
    let xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<components version="0.14" origin="flathub">
  <component type="desktop-application">
    <id>org.banyux.Studio</id>
    <name>BANYUX Studio</name>
    <summary>Creative workstation</summary>
    <description>
      <p>Fast <em>native</em> editor with <code>GTK4</code> tools.</p>
    </description>
    <releases>
      <release version="2.4.0" timestamp="1700000000">
        <description>
          <p>Fixed crash on startup.</p>
        </description>
      </release>
    </releases>
  </component>
</components>"#;

    let recs = parse_appstream_xml_reader(Cursor::new(xml.as_bytes()), "flathub", None)
        .expect("parse appstream xml");
    assert_eq!(recs.len(), 1);
    let desc = &recs[0].description;
    assert!(
        desc.contains("Fast native editor with GTK4 tools."),
        "description must preserve text across inline <em> and <code> tags, got: {desc:?}"
    );
    assert!(
        !desc.contains("Fixed crash on startup"),
        "description must not include <releases><release><description> changelog text, got: {desc:?}"
    );
}

#[test]
fn i6_public_catalog_curl_blocks_https_to_http_redirect_downgrade() {
    let dir = temp_dir("i6_curl");
    let bin_dir = dir.join("bin");
    fs::create_dir_all(&bin_dir).unwrap();
    let recorded_args = dir.join("curl_args.txt");
    let fake_curl = bin_dir.join("curl");
    fs::write(
        &fake_curl,
        format!(
            "#!/usr/bin/python3\nimport sys\nopen({:?}, 'w').write('\\n'.join(sys.argv[1:]))\nsys.exit(22)\n",
            recorded_args.display().to_string()
        ),
    )
    .unwrap();
    fs::set_permissions(&fake_curl, fs::Permissions::from_mode(0o755)).unwrap();

    let prev_path = std::env::var_os("PATH").unwrap_or_default();
    let mut new_path = OsString::from(bin_dir.as_os_str());
    new_path.push(":");
    new_path.push(&prev_path);
    std::env::set_var("PATH", &new_path);
    let _ = fetch_and_cache_public_catalog(
        "https://raw.githubusercontent.com/muktiaji13/banyux-app-hub/main/catalog/apps.json",
        &dir.join("cache"),
    );
    std::env::set_var("PATH", &prev_path);

    let args_txt = fs::read_to_string(&recorded_args).expect("fake curl invoked");
    let args: Vec<&str> = args_txt.lines().collect();
    let redir_pos = args.iter().position(|a| *a == "--proto-redir");
    assert!(
        redir_pos.is_some() && args.get(redir_pos.unwrap() + 1) == Some(&"=https"),
        "curl invocation must enforce --proto-redir =https to block HTTP redirect downgrades: {args:?}"
    );

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn i7_classify_helper_exit_strips_raw_jsonl_from_user_facing_errors() {
    let raw_jsonl_stdout = concat!(
        "{\"event\":\"phase\",\"phase\":\"downloading\",\"percent\":15.0,\"can_cancel\":true,\"detail\":\"Downloading packages\"}\n",
        "{\"event\":\"error\",\"message\":\"E: Unable to fetch archive mirror\"}\n"
    );
    let out = CommandOutput {
        exit_code: Some(100),
        stdout: raw_jsonl_stdout.to_string(),
        stderr: String::new(),
    };
    let logs = vec![
        "Downloading packages".to_string(),
        "Error: E: Unable to fetch archive mirror".to_string(),
    ];
    let err = classify_helper_exit("APT", out, logs).expect_err("non-zero exit must error");
    let rendered = err.to_string();
    assert!(
        rendered.contains("Unable to fetch archive mirror"),
        "human diagnostic must be preserved: {rendered}"
    );
    assert!(
        !rendered.contains("{\"event\":"),
        "raw helper JSONL envelopes must never leak into user-facing error strings: {rendered}"
    );

    // Scoped Flatpak UpdateAll: when only user_scope Flatpak updates exist,
    // --system UpdateAll { user_scope: false } must NOT be enqueued.
    let bk: Arc<dyn PackageBackend> = Arc::new(SlowShutdownBackend {
        started: Arc::new(AtomicBool::new(false)),
        finished_cleanly: Arc::new(AtomicBool::new(false)),
    });
    let user_only_updates = vec![PackageUpdate {
        backend: BackendKind::Flatpak,
        package_id: "org.banyux.Studio".to_string(),
        display_name: "BANYUX Studio".to_string(),
        installed_version: "1.0".to_string(),
        available_version: "1.1".to_string(),
        repository: "flathub".to_string(),
        user_scope: true,
    }];
    let planned = plan_update_all_mutations(&[bk], &user_only_updates);
    assert_eq!(
        planned.len(),
        1,
        "only the user-scope update job should be planned: {planned:?}"
    );
    assert_eq!(
        planned[0].2,
        BackendMutation::UpdateAll { user_scope: true }
    );
}

#[test]
fn i8_pacman_rejects_standalone_refresh_metadata_and_reports_removing_phase() {
    let dir = temp_dir("i8_pacman");
    let sysroot = dir.join("sysroot");
    setup_min_arch_sysroot(&sysroot);

    let runner = Arc::new(RecordingMockRunner::new(vec![
        ":: Processing package changes...",
        "(1/1) removing htop...",
    ]));
    let pac = PacmanBackend::with_sysroot(sysroot, dir.join("cache"), runner.clone());

    // 1. Standalone RefreshMetadata must NOT trigger full system upgrade (-Syu)
    let refresh_res = pac.execute_mutation(
        BackendMutation::RefreshMetadata,
        &CancelToken::new(),
        &mut |_| {},
    );
    assert!(
        matches!(refresh_res, Err(AppHubError::BackendUnavailable(_))),
        "Pacman RefreshMetadata must be rejected rather than running pacman -Syu: {refresh_res:?}"
    );
    assert!(
        runner.calls.lock().unwrap().is_empty(),
        "no pkexec/pacman command may spawn for rejected RefreshMetadata"
    );

    // 2. Removing a package must emit ProgressPhase::Removing, never Installing
    let mut phases = Vec::new();
    pac.execute_mutation(
        BackendMutation::Remove {
            package_id: "htop".to_string(),
            user_scope: false,
        },
        &CancelToken::new(),
        &mut |u| phases.push(u.phase),
    )
    .expect("pacman remove succeeds");
    assert!(
        !phases.contains(&ProgressPhase::Installing),
        "pacman remove must not flash ProgressPhase::Installing on 'Processing package changes': {phases:?}"
    );
    assert!(phases.contains(&ProgressPhase::Removing));

    let _ = fs::remove_dir_all(&dir);
}

struct SlowShutdownBackend {
    started: Arc<AtomicBool>,
    finished_cleanly: Arc<AtomicBool>,
}

impl PackageBackend for SlowShutdownBackend {
    fn kind(&self) -> BackendKind {
        BackendKind::Flatpak
    }
    fn is_available(&self) -> bool {
        true
    }
    fn status_summary(&self) -> BackendStatus {
        BackendStatus {
            backend: BackendKind::Flatpak,
            available: true,
            configured_sources: vec!["flathub".to_string()],
            requires_setup_note: None,
        }
    }
    fn load_index(&self) -> Result<BackendIndex, AppHubError> {
        Ok(BackendIndex::default())
    }
    fn list_installed(&self) -> Result<Vec<PackageRecord>, AppHubError> {
        Ok(Vec::new())
    }
    fn list_updates(&self) -> Result<Vec<PackageUpdate>, AppHubError> {
        Ok(Vec::new())
    }
    fn get_details(&self, _package_id: &str) -> Result<Option<PackageDetails>, AppHubError> {
        Ok(None)
    }
    fn execute_mutation(
        &self,
        _op: BackendMutation,
        _cancel: &CancelToken,
        progress: &mut dyn FnMut(ProgressUpdate),
    ) -> Result<MutationOutcome, AppHubError> {
        progress(ProgressUpdate {
            phase: ProgressPhase::Installing,
            percent: Some(80.0),
            message: "Deploying ostree commit".to_string(),
            can_cancel: false,
        });
        self.started.store(true, Ordering::SeqCst);
        std::thread::sleep(Duration::from_millis(160));
        self.finished_cleanly.store(true, Ordering::SeqCst);
        Ok(MutationOutcome {
            summary: "Deployed".to_string(),
            log_lines: Vec::new(),
        })
    }
}

#[test]
fn i9_operation_manager_shutdown_waits_for_in_flight_worker() {
    let started = Arc::new(AtomicBool::new(false));
    let finished = Arc::new(AtomicBool::new(false));
    let bk: Arc<dyn PackageBackend> = Arc::new(SlowShutdownBackend {
        started: started.clone(),
        finished_cleanly: finished.clone(),
    });
    let (mgr, _rx) = OperationManager::spawn(vec![bk]);
    let id = mgr
        .enqueue(
            "Install Studio".to_string(),
            BackendKind::Flatpak,
            BackendMutation::Install {
                package_id: "org.banyux.Studio".to_string(),
                remote: Some("flathub".to_string()),
                user_scope: true,
            },
        )
        .unwrap();

    while !started.load(Ordering::SeqCst) {
        std::thread::sleep(Duration::from_millis(5));
    }
    mgr.shutdown();
    assert!(
        finished.load(Ordering::SeqCst),
        "OperationManager::shutdown() must join the worker thread so active commits finish cleanly"
    );
    let snaps = mgr.snapshots();
    assert_eq!(
        snaps.iter().find(|s| s.id == id).unwrap().status,
        OperationStatus::Completed
    );

    // Verify secondary instance CLI argv extractor forwards --open-page to primary instance
    assert_eq!(
        extract_open_page_from_args(&["--open-page".to_string(), "updates".to_string()]),
        Some(AppPage::Updates)
    );
    assert_eq!(extract_open_page_from_args(&[]), None);
}

#[test]
fn i10_status_json_includes_update_check_policy_field() {
    let dir = temp_dir("i10_status");
    let settings = SettingsStore::new(dir.join("cfg"));
    let json_raw = render_status_json(&[], &settings);
    let parsed: serde_json::Value = serde_json::from_str(&json_raw).expect("valid status json");
    assert_eq!(
        parsed.get("update_check_policy").and_then(|v| v.as_str()),
        Some("manual"),
        "Control Center --status-json contract (Spec §10.4) must include update_check_policy"
    );
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn i11_docs_enforce_pacman_syu_and_strictly_measured_benchmarks() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let readme = fs::read_to_string(root.join("README.md")).expect("read README.md");
    assert!(
        !readme.contains("pacman -Sy "),
        "README.md must never recommend partial-upgrade 'pacman -Sy <pkg>'"
    );
    assert!(
        readme.contains("pacman -Syu --needed"),
        "README.md Arch instructions must use 'pacman -Syu --needed'"
    );

    let budget = fs::read_to_string(root.join("docs/resource-budget.md"))
        .expect("read docs/resource-budget.md");
    assert!(
        !budget.contains("< 80 ms") && !budget.contains("< 3 ms"),
        "docs/resource-budget.md must contain only measured empirical values, not unmeasured release estimates"
    );
}
