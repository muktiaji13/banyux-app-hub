// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Mukutist

use crate::catalog::cache::VersionedCacheStore;
use crate::config::settings::SettingsStore;
use crate::package::apt::AptBackend;
use crate::package::backend::PackageBackend;
use crate::package::banyux::BanyuxReleaseBackend;
use crate::package::flatpak::FlatpakBackend;
use crate::package::model::BackendKind;
use crate::package::pacman::PacmanBackend;
use crate::ui::{current_idle_timer_count, AppHubShell, RcShell};
use gtk4::prelude::*;
use libadwaita as adw;
use serde::Serialize;
use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;
use std::sync::Arc;

pub const APP_ID: &str = "org.banyux.AppHub";
pub const APP_NAME: &str = "BANYUX App Hub";
pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AppPage {
    Home,
    Search,
    Categories,
    AppDetails,
    Installed,
    Updates,
    Queue,
    Settings,
}

impl AppPage {
    pub fn stack_name(self) -> &'static str {
        match self {
            Self::Home => "home",
            Self::Search => "search",
            Self::Categories => "categories",
            Self::AppDetails => "details",
            Self::Installed => "installed",
            Self::Updates => "updates",
            Self::Queue => "queue",
            Self::Settings => "settings",
        }
    }

    pub fn parse_slug(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "home" => Some(Self::Home),
            "search" => Some(Self::Search),
            "categories" => Some(Self::Categories),
            "details" | "app-details" => Some(Self::AppDetails),
            "installed" => Some(Self::Installed),
            "updates" => Some(Self::Updates),
            "queue" => Some(Self::Queue),
            "settings" => Some(Self::Settings),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CliAction {
    PrintVersion,
    PrintHelp,
    Doctor,
    StatusJson,
    LaunchGui(AppPage),
}

pub fn parse_cli_args(args: &[String]) -> Result<CliAction, String> {
    if args.is_empty() {
        return Ok(CliAction::LaunchGui(AppPage::Home));
    }
    match args[0].as_str() {
        "-V" | "--version" if args.len() == 1 => Ok(CliAction::PrintVersion),
        "-h" | "--help" if args.len() == 1 => Ok(CliAction::PrintHelp),
        "--doctor" if args.len() == 1 => Ok(CliAction::Doctor),
        "--status-json" if args.len() == 1 => Ok(CliAction::StatusJson),
        "--open-page" if args.len() == 2 => AppPage::parse_slug(&args[1])
            .map(CliAction::LaunchGui)
            .ok_or_else(|| format!("Unknown page '{}' (expected home|search|categories|installed|updates|queue|settings)", args[1])),
        other => Err(format!("Unrecognized option '{other}'. Run with --help for usage.")),
    }
}

pub fn extract_open_page_from_args(args: &[String]) -> Option<AppPage> {
    let mut idx = 0usize;
    while idx < args.len() {
        if args[idx] == "--open-page" {
            if let Some(slug) = args.get(idx + 1) {
                return AppPage::parse_slug(slug);
            }
        }
        idx += 1;
    }
    None
}

pub fn default_host_backends(cache_dir: &Path) -> Vec<Arc<dyn PackageBackend>> {
    vec![
        Arc::new(BanyuxReleaseBackend::new_host(cache_dir.to_path_buf())),
        Arc::new(AptBackend::new_host(cache_dir.to_path_buf())),
        Arc::new(PacmanBackend::new_host(cache_dir.to_path_buf())),
        Arc::new(FlatpakBackend::new_host(cache_dir.to_path_buf())),
    ]
}

#[derive(Serialize)]
struct ControlCenterStatusPayload {
    app_id: &'static str,
    app_name: &'static str,
    version: &'static str,
    installed: bool,
    flathub_configured: bool,
    default_source_policy: String,
    update_check_policy: &'static str,
    backends: Vec<crate::package::model::BackendStatus>,
}

pub fn render_status_json(
    backends: &[Arc<dyn PackageBackend>],
    settings_store: &SettingsStore,
) -> String {
    let statuses: Vec<_> = backends.iter().map(|b| b.status_summary()).collect();
    let flathub_configured = statuses.iter().any(|s| {
        s.backend == BackendKind::Flatpak
            && s.available
            && s.configured_sources.iter().any(|r| r == "flathub")
    });
    let cfg = settings_store
        .load()
        .map(|r| r.settings)
        .unwrap_or_default();
    let payload = ControlCenterStatusPayload {
        app_id: APP_ID,
        app_name: APP_NAME,
        version: APP_VERSION,
        installed: true,
        flathub_configured,
        default_source_policy: format!("{:?}", cfg.source_preference),
        update_check_policy: "manual",
        backends: statuses,
    };
    serde_json::to_string_pretty(&payload).unwrap_or_else(|_| "{}".to_string())
}

pub fn render_doctor_report(
    backends: &[Arc<dyn PackageBackend>],
    settings_store: &SettingsStore,
    cache_dir: &Path,
) -> String {
    let mut lines = vec![
        format!("{APP_NAME} ({APP_ID}) v{APP_VERSION}"),
        format!("Config Dir : {}", settings_store.config_dir().display()),
        format!("Cache Dir  : {}", cache_dir.display()),
    ];
    for b in backends {
        let st = b.status_summary();
        lines.push(format!(
            "Backend {:<8}: available={} sources={:?}",
            st.backend.display_label(),
            st.available,
            st.configured_sources
        ));
    }
    lines.join("\n")
}

pub fn active_idle_timer_count() -> usize {
    current_idle_timer_count()
}

pub fn run_gui(initial_page: AppPage) -> i32 {
    if std::env::var_os("GSK_RENDERER").is_none() {
        std::env::set_var("GSK_RENDERER", "cairo");
    }
    if adw::init().is_err() {
        eprintln!("Error: Failed to initialize GTK4 / libadwaita display.");
        return 1;
    }

    let app = adw::Application::builder()
        .application_id(APP_ID)
        .flags(gtk4::gio::ApplicationFlags::HANDLES_COMMAND_LINE)
        .build();
    let held_shell: Rc<RefCell<Option<RcShell>>> = Rc::new(RefCell::new(None));
    let held_cmdline = held_shell.clone();

    app.connect_command_line(move |adw_app, cmdline| {
        let arg_strings: Vec<String> = cmdline
            .arguments()
            .into_iter()
            .skip(1)
            .map(|os| os.to_string_lossy().into_owned())
            .collect();
        let requested_page = extract_open_page_from_args(&arg_strings);

        if let Some(existing) = held_cmdline.borrow().as_ref() {
            if let Some(page) = requested_page {
                existing.navigate_to(page);
            }
            existing.window().present();
            return 0;
        }

        let settings_store = SettingsStore::default_user_store();
        let cache_store = VersionedCacheStore::default_user_store();
        let cache_dir = cache_store.cache_dir().to_path_buf();
        let backends = default_host_backends(&cache_dir);

        match AppHubShell::build_with_backends(
            adw_app,
            backends,
            settings_store,
            cache_dir,
            requested_page.unwrap_or(initial_page),
        ) {
            Ok(shell) => {
                shell.window().maximize();
                shell.window().present();
                *held_cmdline.borrow_mut() = Some(shell);
                0
            }
            Err(e) => {
                eprintln!("Error initializing BANYUX App Hub UI: {e}");
                1
            }
        }
    });

    let raw_args: Vec<String> = std::env::args().collect();
    let code = app.run_with_args(&raw_args);
    if let Some(shell) = held_shell.borrow_mut().take() {
        shell.shutdown();
    }
    if code == gtk4::glib::ExitCode::SUCCESS {
        0
    } else {
        1
    }
}
