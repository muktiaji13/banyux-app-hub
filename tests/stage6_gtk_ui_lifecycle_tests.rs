// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Mukutist

use banyux_app_hub::app::{active_idle_timer_count, AppPage, APP_ID};
use banyux_app_hub::catalog::schema::CatalogCategory;
use banyux_app_hub::config::settings::SettingsStore;
use banyux_app_hub::error::AppHubError;
use banyux_app_hub::package::backend::PackageBackend;
use banyux_app_hub::package::model::{
    BackendIndex, BackendKind, BackendMutation, BackendStatus, CancelToken, InstallState,
    MutationOutcome, OriginNote, PackageDetails, PackageKind, PackageRecord, PackageUpdate,
    ProgressPhase, ProgressUpdate,
};
use banyux_app_hub::ui::AppHubShell;
use gtk4::glib;
use gtk4::prelude::*;
use libadwaita as adw;
use std::collections::HashSet;
use std::fs;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

struct UiFixtureBackend {
    kind: BackendKind,
    installed: Mutex<HashSet<String>>,
}

impl UiFixtureBackend {
    fn new(kind: BackendKind, initial_installed: &[&str]) -> Self {
        Self {
            kind,
            installed: Mutex::new(initial_installed.iter().map(|s| (*s).to_string()).collect()),
        }
    }
}

impl PackageBackend for UiFixtureBackend {
    fn kind(&self) -> BackendKind {
        self.kind
    }

    fn is_available(&self) -> bool {
        true
    }

    fn status_summary(&self) -> BackendStatus {
        BackendStatus {
            backend: self.kind,
            available: true,
            configured_sources: vec![self.kind.as_str().to_string()],
            requires_setup_note: None,
        }
    }

    fn load_index(&self) -> Result<BackendIndex, AppHubError> {
        let inst = self.installed.lock().unwrap();
        let packages = match self.kind {
            BackendKind::Apt => vec![
                PackageRecord {
                    backend: BackendKind::Apt,
                    package_id: "vlc".to_string(),
                    app_id: None,
                    display_name: "VLC".to_string(),
                    summary: "Multimedia player".to_string(),
                    description: "VLC media player".to_string(),
                    version: "3.0.21-1".to_string(),
                    repository: "noble-universe".to_string(),
                    license: Some("GPL-2.0-or-later".to_string()),
                    homepage: Some("https://www.videolan.org/vlc/".to_string()),
                    developer: Some("VideoLAN".to_string()),
                    categories: vec!["Multimedia".to_string()],
                    icon_name: Some("vlc".to_string()),
                    icon_path: None,
                    screenshots: Vec::new(),
                    download_size_bytes: Some(14_000_000),
                    installed_size_bytes: Some(58_000_000),
                    dependencies: vec!["libc6".to_string()],
                    kind: PackageKind::DesktopApp,
                    origin_note: OriginNote::None,
                    install_state: if inst.contains("vlc") {
                        InstallState::Installed {
                            version: "3.0.21-1".to_string(),
                        }
                    } else {
                        InstallState::NotInstalled
                    },
                    user_scope: false,
                },
                PackageRecord {
                    backend: BackendKind::Apt,
                    package_id: "geany".to_string(),
                    app_id: None,
                    display_name: "Geany".to_string(),
                    summary: "Lightweight IDE".to_string(),
                    description: "Fast GTK IDE".to_string(),
                    version: "2.0-1".to_string(),
                    repository: "noble-universe".to_string(),
                    license: Some("GPL-2.0-or-later".to_string()),
                    homepage: Some("https://www.geany.org/".to_string()),
                    developer: Some("Geany Team".to_string()),
                    categories: vec!["Development".to_string()],
                    icon_name: Some("geany".to_string()),
                    icon_path: None,
                    screenshots: Vec::new(),
                    download_size_bytes: None,
                    installed_size_bytes: None,
                    dependencies: Vec::new(),
                    kind: PackageKind::DesktopApp,
                    origin_note: OriginNote::None,
                    install_state: InstallState::UpdateAvailable {
                        installed: "1.38-1".to_string(),
                        available: "2.0-1".to_string(),
                    },
                    user_scope: false,
                },
            ],
            BackendKind::Flatpak => vec![PackageRecord {
                backend: BackendKind::Flatpak,
                package_id: "org.videolan.VLC".to_string(),
                app_id: Some("org.videolan.VLC".to_string()),
                display_name: "VLC Media Player".to_string(),
                summary: "Multimedia player".to_string(),
                description: "VLC Flatpak".to_string(),
                version: "3.0.21".to_string(),
                repository: "flathub".to_string(),
                license: Some("GPL-2.0-or-later".to_string()),
                homepage: Some("https://www.videolan.org/vlc/".to_string()),
                developer: Some("VideoLAN".to_string()),
                categories: vec!["Multimedia".to_string()],
                icon_name: Some("vlc".to_string()),
                icon_path: None,
                screenshots: Vec::new(),
                download_size_bytes: None,
                installed_size_bytes: None,
                dependencies: Vec::new(),
                kind: PackageKind::DesktopApp,
                origin_note: OriginNote::None,
                install_state: if inst.contains("org.videolan.VLC") {
                    InstallState::Installed {
                        version: "3.0.21".to_string(),
                    }
                } else {
                    InstallState::NotInstalled
                },
                user_scope: true,
            }],
            BackendKind::Pacman | BackendKind::Banyux => Vec::new(),
        };
        Ok(BackendIndex {
            backend: Some(self.kind),
            packages,
            configured_sources: vec!["flathub".to_string(), "noble-universe".to_string()],
        })
    }

    fn list_installed(&self) -> Result<Vec<PackageRecord>, AppHubError> {
        Ok(self
            .load_index()?
            .packages
            .into_iter()
            .filter(|p| p.install_state.is_installed())
            .collect())
    }

    fn list_updates(&self) -> Result<Vec<PackageUpdate>, AppHubError> {
        let mut out = Vec::new();
        for p in self.load_index()?.packages {
            if let InstallState::UpdateAvailable {
                installed,
                available,
            } = p.install_state
            {
                out.push(PackageUpdate {
                    backend: self.kind,
                    package_id: p.package_id,
                    display_name: p.display_name,
                    installed_version: installed,
                    available_version: available,
                    repository: p.repository,
                    user_scope: p.user_scope,
                });
            }
        }
        Ok(out)
    }

    fn get_details(&self, _package_id: &str) -> Result<Option<PackageDetails>, AppHubError> {
        Ok(None)
    }

    fn execute_mutation(
        &self,
        op: BackendMutation,
        _cancel: &CancelToken,
        progress: &mut dyn FnMut(ProgressUpdate),
    ) -> Result<MutationOutcome, AppHubError> {
        if let BackendMutation::Install { package_id, .. } = op {
            progress(ProgressUpdate {
                phase: ProgressPhase::Downloading,
                percent: Some(50.0),
                message: format!("Downloading {package_id}"),
                can_cancel: true,
            });
            progress(ProgressUpdate {
                phase: ProgressPhase::Installing,
                percent: Some(90.0),
                message: format!("Installing {package_id}"),
                can_cancel: false,
            });
            self.installed.lock().unwrap().insert(package_id.clone());
            return Ok(MutationOutcome {
                summary: format!("Installed {package_id}"),
                log_lines: vec![format!("Done {package_id}")],
            });
        }
        Ok(MutationOutcome {
            summary: "ok".to_string(),
            log_lines: Vec::new(),
        })
    }
}

fn pump_gtk_for(duration: Duration) {
    let ctx = glib::MainContext::default();
    let deadline = Instant::now() + duration;
    while Instant::now() < deadline {
        while ctx.iteration(false) {}
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn find_cancel_button(root: &gtk4::Widget) -> Option<gtk4::Button> {
    if let Ok(btn) = root.clone().downcast::<gtk4::Button>() {
        if btn.label().as_deref() == Some("Cancel") {
            return Some(btn);
        }
    }
    let mut child = root.first_child();
    while let Some(c) = child {
        if let Some(found) = find_cancel_button(&c) {
            return Some(found);
        }
        child = c.next_sibling();
    }
    None
}

fn find_log_expander(root: &gtk4::Widget) -> Option<gtk4::Expander> {
    if let Ok(exp) = root.clone().downcast::<gtk4::Expander>() {
        if exp.label().as_deref() == Some("Transaction Output Log") {
            return Some(exp);
        }
    }
    let mut child = root.first_child();
    while let Some(c) = child {
        if let Some(found) = find_log_expander(&c) {
            return Some(found);
        }
        child = c.next_sibling();
    }
    None
}

struct SlowAsyncGuiBackend {
    allow_index_finish: Arc<AtomicBool>,
    index_finished: Arc<AtomicBool>,
    list_updates_calls: Arc<AtomicUsize>,
    in_commit_gate: Arc<AtomicBool>,
    release_job: Arc<AtomicBool>,
}

impl PackageBackend for SlowAsyncGuiBackend {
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
        let gate_deadline = Instant::now() + Duration::from_secs(3);
        while !self.allow_index_finish.load(Ordering::SeqCst) && Instant::now() < gate_deadline {
            std::thread::sleep(Duration::from_millis(10));
        }
        self.index_finished.store(true, Ordering::SeqCst);
        Ok(BackendIndex {
            backend: Some(BackendKind::Flatpak),
            packages: vec![PackageRecord {
                backend: BackendKind::Flatpak,
                package_id: "org.videolan.VLC".to_string(),
                app_id: Some("org.videolan.VLC".to_string()),
                display_name: "VLC Media Player".to_string(),
                summary: "Multimedia player".to_string(),
                description: "VLC Flatpak".to_string(),
                version: "3.0.21".to_string(),
                repository: "flathub".to_string(),
                license: Some("GPL-2.0-or-later".to_string()),
                homepage: Some("https://www.videolan.org/vlc/".to_string()),
                developer: Some("VideoLAN".to_string()),
                categories: vec!["Multimedia".to_string()],
                icon_name: Some("vlc".to_string()),
                icon_path: None,
                screenshots: Vec::new(),
                download_size_bytes: None,
                installed_size_bytes: None,
                dependencies: Vec::new(),
                kind: PackageKind::DesktopApp,
                origin_note: OriginNote::None,
                install_state: InstallState::NotInstalled,
                user_scope: true,
            }],
            configured_sources: vec!["flathub".to_string()],
        })
    }
    fn list_installed(&self) -> Result<Vec<PackageRecord>, AppHubError> {
        Ok(Vec::new())
    }
    fn list_updates(&self) -> Result<Vec<PackageUpdate>, AppHubError> {
        self.list_updates_calls.fetch_add(1, Ordering::SeqCst);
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
            phase: ProgressPhase::Downloading,
            percent: Some(25.0),
            message: "Fetching bundle chunk 1".to_string(),
            can_cancel: true,
        });
        while !self.in_commit_gate.load(Ordering::SeqCst) {
            std::thread::sleep(Duration::from_millis(15));
        }
        progress(ProgressUpdate {
            phase: ProgressPhase::Installing,
            percent: Some(85.0),
            message: "Committing ostree deployment".to_string(),
            can_cancel: false,
        });
        while !self.release_job.load(Ordering::SeqCst) {
            std::thread::sleep(Duration::from_millis(15));
        }
        Ok(MutationOutcome {
            summary: "Installed VLC".to_string(),
            log_lines: vec!["Done".to_string()],
        })
    }
}

struct LongSourcesVmFixtureBackend;

impl PackageBackend for LongSourcesVmFixtureBackend {
    fn kind(&self) -> BackendKind {
        BackendKind::Apt
    }
    fn is_available(&self) -> bool {
        true
    }
    fn status_summary(&self) -> BackendStatus {
        let mut sources = Vec::new();
        for suite in [
            "noble",
            "noble-updates",
            "noble-backports",
            "noble-security",
            "noble-proposed",
        ] {
            for comp in ["main", "universe", "restricted", "multiverse", "partner"] {
                sources.push(format!("archive.ubuntu.com_ubuntu_dists_{suite}_{comp}"));
            }
        }
        BackendStatus {
            backend: BackendKind::Apt,
            available: true,
            configured_sources: sources,
            requires_setup_note: None,
        }
    }
    fn load_index(&self) -> Result<BackendIndex, AppHubError> {
        let long_summary = "Extremely long multi-clause description for a Debian/Ubuntu/BANYUX OS package that previously forced GTK4 Stack width expansion beyond a 1024px VM monitor screen".repeat(2);
        let long_repo = "https://archive.ubuntu.com/ubuntu/dists/noble-updates/universe/binary-amd64/Packages.xz".to_string();
        Ok(BackendIndex {
            backend: Some(BackendKind::Apt),
            packages: vec![PackageRecord {
                backend: BackendKind::Apt,
                package_id: "ubuntu-very-long-package-identifier-for-vm-layout-check".to_string(),
                app_id: Some("org.videolan.VLC".to_string()),
                display_name: "Very Long Application Title For VM Display Regression Check"
                    .to_string(),
                summary: long_summary.clone(),
                description: long_summary,
                version: "1.2.3+dfsg1-0ubuntu0.24.04.99".to_string(),
                repository: long_repo,
                license: Some("GPL-3.0-or-later".to_string()),
                homepage: Some(
                    "https://example.banyux.org/very/long/path/that/must/wrap/cleanly/inside/vm/windows/without/forcing/min/width".to_string(),
                ),
                developer: Some("BANYUX QA Lab".to_string()),
                categories: vec!["Multimedia".to_string()],
                icon_name: Some("vlc".to_string()),
                icon_path: None,
                screenshots: vec![
                    "https://cdn.example.org/screenshots/very/long/screenshot/url/1920x1080.png"
                        .to_string(),
                ],
                download_size_bytes: Some(12_345_678),
                installed_size_bytes: Some(45_678_901),
                dependencies: Vec::new(),
                kind: PackageKind::DesktopApp,
                origin_note: OriginNote::None,
                install_state: InstallState::UpdateAvailable {
                    installed: "1.2.2+dfsg1-0ubuntu0.24.04.1".to_string(),
                    available: "1.2.3+dfsg1-0ubuntu0.24.04.99".to_string(),
                },
                user_scope: false,
            }],
            configured_sources: self.status_summary().configured_sources,
        })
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
        _progress: &mut dyn FnMut(ProgressUpdate),
    ) -> Result<MutationOutcome, AppHubError> {
        Ok(MutationOutcome {
            summary: "No-op".to_string(),
            log_lines: Vec::new(),
        })
    }
}

fn main() {
    adw::init().expect("initialize GTK4 + libadwaita under Xvfb");

    let tmp = std::env::temp_dir().join(format!("banyux_ah_gtk_test_{}", std::process::id()));
    let _ = fs::remove_dir_all(&tmp);
    let settings_store = SettingsStore::new(tmp.join("cfg"));
    let cache_dir = tmp.join("cache");

    let app = adw::Application::builder()
        .application_id(format!("{APP_ID}.Stage6Test"))
        .flags(gtk4::gio::ApplicationFlags::NON_UNIQUE)
        .build();
    app.register(gtk4::gio::Cancellable::NONE)
        .expect("register GApplication so startup signal fires cleanly");
    let backends: Vec<Arc<dyn PackageBackend>> = vec![
        Arc::new(UiFixtureBackend::new(BackendKind::Apt, &["geany"])),
        Arc::new(UiFixtureBackend::new(BackendKind::Flatpak, &[])),
    ];

    let ctrl =
        AppHubShell::build_with_backends(&app, backends, settings_store, cache_dir, AppPage::Home)
            .expect("construct AppHubShell window");

    ctrl.window().present();
    pump_gtk_for(Duration::from_millis(80));

    assert_eq!(
        active_idle_timer_count(),
        0,
        "idle UI must have 0 recurring timers"
    );
    assert_eq!(ctrl.current_page_name(), "home");

    // Navigate across all 8 views
    for page in [
        AppPage::Search,
        AppPage::Categories,
        AppPage::Installed,
        AppPage::Updates,
        AppPage::Queue,
        AppPage::Settings,
        AppPage::Home,
    ] {
        ctrl.navigate_to(page);
        pump_gtk_for(Duration::from_millis(15));
        assert_eq!(ctrl.current_page_name(), page.stack_name());
    }

    // Search & Category filter
    let vlc_hits = ctrl.set_search_query_immediate("vlc");
    assert!(vlc_hits >= 1, "search for 'vlc' must match VLC");
    let mm_hits = ctrl.select_category(CatalogCategory::Multimedia);
    assert!(mm_hits >= 1, "Multimedia category must list curated apps");

    // App Details + Source switching (APT vs Flatpak) + Non-blocking Install -> Queue -> Installed
    assert!(ctrl.open_app_details("org.videolan.VLC"));
    assert_eq!(ctrl.current_page_name(), "details");
    assert_eq!(ctrl.installed_visible_count(), 1); // initially only geany
    assert_eq!(ctrl.updates_visible_count(), 1); // geany 1.38 -> 2.0

    let src0 = ctrl.select_details_source_index(0).expect("source 0");
    let src1 = ctrl.select_details_source_index(1).expect("source 1");
    assert_ne!(
        src0, src1,
        "multi-source selector must switch between APT and Flatpak"
    );
    let _ = ctrl.select_details_source_index(0);

    let _op_id = ctrl
        .trigger_install_selected_details_source()
        .expect("enqueue VLC install");

    // Pump GTK loop while worker thread executes install and triggers index refresh
    let deadline = Instant::now() + Duration::from_secs(4);
    while Instant::now() < deadline && ctrl.installed_visible_count() < 2 {
        pump_gtk_for(Duration::from_millis(30));
    }
    assert!(ctrl.queue_item_count() >= 1);
    assert_eq!(
        ctrl.installed_visible_count(),
        2,
        "Installed view must automatically update to 2 after VLC installation completes"
    );

    ctrl.shutdown();
    ctrl.window().close();
    pump_gtk_for(Duration::from_millis(30));

    // Regression C3, C4 & I9:
    // - C4: build_with_backends must NOT block the GTK main thread on slow load_index()
    //       and must NOT invoke Flatpak network list_updates() automatically on startup.
    // - C3: QueueView must keep persistent Cancel GtkButton and GtkExpander widgets across 40ms ticks.
    // - I9: Closing the window during a non-cancellable commit must be blocked until commit finishes.
    let allow_index_finish = Arc::new(AtomicBool::new(false));
    let index_finished = Arc::new(AtomicBool::new(false));
    let list_updates_calls = Arc::new(AtomicUsize::new(0));
    let in_commit_gate = Arc::new(AtomicBool::new(false));
    let release_job = Arc::new(AtomicBool::new(false));
    let slow_bk: Vec<Arc<dyn PackageBackend>> = vec![Arc::new(SlowAsyncGuiBackend {
        allow_index_finish: allow_index_finish.clone(),
        index_finished: index_finished.clone(),
        list_updates_calls: list_updates_calls.clone(),
        in_commit_gate: in_commit_gate.clone(),
        release_job: release_job.clone(),
    })];
    let ctrl2 = AppHubShell::build_with_backends(
        &app,
        slow_bk,
        SettingsStore::new(tmp.join("cfg2")),
        tmp.join("cache2"),
        AppPage::Queue,
    )
    .expect("construct non-blocking AppHubShell");
    assert!(
        !index_finished.load(Ordering::SeqCst),
        "C4: build_with_backends blocked main thread waiting for SlowAsyncGuiBackend::load_index()"
    );
    allow_index_finish.store(true, Ordering::SeqCst);
    ctrl2.window().present();
    pump_gtk_for(Duration::from_millis(200));
    assert!(
        index_finished.load(Ordering::SeqCst),
        "C4: background load_index worker did not finish after release"
    );
    assert_eq!(
        list_updates_calls.load(Ordering::SeqCst),
        0,
        "C4: startup must never call Flatpak network list_updates() automatically"
    );

    assert!(ctrl2.open_app_details("org.videolan.VLC"));
    ctrl2.navigate_to(AppPage::Queue);
    let _job_id = ctrl2
        .trigger_install_selected_details_source()
        .expect("enqueue slow VLC install");
    pump_gtk_for(Duration::from_millis(90));

    let win_widget: gtk4::Widget = ctrl2.window().upcast();
    let btn1 = find_cancel_button(&win_widget).expect("Cancel button visible during Downloading");
    let exp1 = find_log_expander(&win_widget).expect("Log expander visible during Downloading");
    exp1.set_expanded(true);
    let btn1_ptr = btn1.as_ptr();
    let exp1_ptr = exp1.as_ptr();

    // Pump across multiple 40ms ticks while job remains in Downloading
    pump_gtk_for(Duration::from_millis(130));
    let btn2 = find_cancel_button(&win_widget).expect("Cancel button still visible");
    let exp2 = find_log_expander(&win_widget).expect("Log expander still visible");
    assert_eq!(
        btn1_ptr,
        btn2.as_ptr(),
        "C3: QueueView recreated Cancel GtkButton mid-flight, breaking mouse clicks"
    );
    assert_eq!(
        exp1_ptr,
        exp2.as_ptr(),
        "C3: QueueView recreated GtkExpander mid-flight"
    );
    assert!(
        exp2.is_expanded(),
        "C3: QueueView collapsed user-opened Transaction Output Log expander"
    );

    // Advance job into non-cancellable commit phase and verify window close is blocked (I9)
    in_commit_gate.store(true, Ordering::SeqCst);
    pump_gtk_for(Duration::from_millis(90));
    ctrl2.window().close();
    pump_gtk_for(Duration::from_millis(40));
    assert!(
        ctrl2.window().is_visible(),
        "I9: closing window must be blocked while a non-cancellable commit is active"
    );

    // Release commit and verify shutdown + close succeeds cleanly
    release_job.store(true, Ordering::SeqCst);
    pump_gtk_for(Duration::from_millis(120));
    ctrl2.shutdown();
    ctrl2.window().close();
    pump_gtk_for(Duration::from_millis(30));

    // Regression VM-Display: 25 long Ubuntu APT sources + long package strings must NEVER
    // balloon the window's minimum width past a 1024px/800px VM screen (which blocks maximize!).
    let vm_bk: Vec<Arc<dyn PackageBackend>> = vec![Arc::new(LongSourcesVmFixtureBackend)];
    let ctrl3 = AppHubShell::build_with_backends(
        &app,
        vm_bk,
        SettingsStore::new(tmp.join("cfg3")),
        tmp.join("cache3"),
        AppPage::Home,
    )
    .expect("construct VM-width regression shell");
    ctrl3.window().present();
    pump_gtk_for(Duration::from_millis(150));
    assert!(
        ctrl3.window().is_resizable(),
        "App Hub window must remain resizable for WM maximize/fullscreen"
    );
    assert!(ctrl3.open_app_details("org.videolan.VLC"));
    for page in [
        AppPage::Home,
        AppPage::Search,
        AppPage::Categories,
        AppPage::Installed,
        AppPage::Updates,
        AppPage::Queue,
        AppPage::Settings,
        AppPage::AppDetails,
    ] {
        ctrl3.navigate_to(page);
        pump_gtk_for(Duration::from_millis(20));
        let (min_w, _nat_w, _, _) = ctrl3.window().measure(gtk4::Orientation::Horizontal, -1);
        assert!(
            min_w <= 720,
            "Page {:?} forced window minimum width {min_w}px (> 720px), overflowing VM displays and blocking maximize!",
            page
        );
    }
    ctrl3.shutdown();
    ctrl3.window().close();
    pump_gtk_for(Duration::from_millis(30));

    let _ = fs::remove_dir_all(&tmp);
    println!("stage6_gtk_ui_lifecycle_tests: ALL 8 VIEWS, VM-WIDTH & QUEUE LIFECYCLE PASSED");
}
