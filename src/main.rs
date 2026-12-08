// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Mukutist

use banyux_app_hub::app::{
    default_host_backends, parse_cli_args, render_doctor_report, render_status_json, run_gui,
    CliAction, APP_ID, APP_NAME, APP_VERSION,
};
use banyux_app_hub::catalog::cache::VersionedCacheStore;
use banyux_app_hub::config::settings::SettingsStore;
use banyux_app_hub::security::validation::ensure_not_root;
use std::process::ExitCode;

fn main() -> ExitCode {
    // SAFETY: `geteuid` is an async-signal-safe POSIX syscall taking no arguments.
    let euid = unsafe { libc::geteuid() };
    if let Err(err) = ensure_not_root(euid) {
        eprintln!("Error: {err}");
        return ExitCode::FAILURE;
    }

    let args: Vec<String> = std::env::args().skip(1).collect();
    let action = match parse_cli_args(&args) {
        Ok(a) => a,
        Err(msg) => {
            eprintln!("Error: {msg}");
            return ExitCode::from(2);
        }
    };

    match action {
        CliAction::PrintVersion => {
            println!("banyux-app-hub {APP_VERSION}");
            ExitCode::SUCCESS
        }
        CliAction::PrintHelp => {
            println!(
                "{APP_NAME} ({APP_ID}) v{APP_VERSION}\n\
                 Usage:\n  \
                   banyux-app-hub                       Launch GTK4 Application Store\n  \
                   banyux-app-hub --open-page <PAGE>    Open directly to home|search|categories|installed|updates|queue|settings\n  \
                   banyux-app-hub --status-json         Print machine-readable status JSON for BANYUX Control Center\n  \
                   banyux-app-hub --doctor              Inspect detected package manager backends and XDG paths\n  \
                   banyux-app-hub --version             Print version"
            );
            ExitCode::SUCCESS
        }
        CliAction::StatusJson => {
            let settings_store = SettingsStore::default_user_store();
            let cache_store = VersionedCacheStore::default_user_store();
            let backends = default_host_backends(cache_store.cache_dir());
            println!("{}", render_status_json(&backends, &settings_store));
            ExitCode::SUCCESS
        }
        CliAction::Doctor => {
            let settings_store = SettingsStore::default_user_store();
            let cache_store = VersionedCacheStore::default_user_store();
            let backends = default_host_backends(cache_store.cache_dir());
            println!(
                "{}",
                render_doctor_report(&backends, &settings_store, cache_store.cache_dir())
            );
            ExitCode::SUCCESS
        }
        CliAction::LaunchGui(page) => {
            if run_gui(page) == 0 {
                ExitCode::SUCCESS
            } else {
                ExitCode::FAILURE
            }
        }
    }
}
