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
            BackendKind::Pacman => Vec::new(),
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

fn main() {
    adw::init().expect("initialize GTK4 + libadwaita under Xvfb");

    let tmp = std::env::temp_dir().join(format!("banyux_ah_gtk_test_{}", std::process::id()));
    let _ = fs::remove_dir_all(&tmp);
    let settings_store = SettingsStore::new(tmp.join("cfg"));
    let cache_dir = tmp.join("cache");

    let app = adw::Application::builder().application_id(APP_ID).build();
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
    let _ = fs::remove_dir_all(&tmp);
    println!("stage6_gtk_ui_lifecycle_tests: ALL 8 VIEWS & QUEUE LIFECYCLE PASSED");
}
