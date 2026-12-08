// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Mukutist
//
// Stateless PolicyKit helper for BANYUX App Hub (org.banyux.AppHub).
// Zero GTK4/libadwaita linkage, zero shell execution, strict package ID re-validation.

use banyux_app_hub::security::authorization::{parse_helper_argv, HelperSubcommand};
use std::process::ExitCode;

fn sanitize_environment() {
    let allowed = ["PATH", "TERM"];
    let current_vars: Vec<(String, String)> = std::env::vars().collect();
    for (k, _) in current_vars {
        if !allowed.contains(&k.as_str()) {
            std::env::remove_var(&k);
        }
    }
    std::env::set_var("PATH", "/usr/sbin:/usr/bin:/sbin:/bin");
    std::env::set_var("LC_ALL", "C.UTF-8");
    std::env::set_var("LANG", "C.UTF-8");
    std::env::set_var("DEBIAN_FRONTEND", "noninteractive");
}

fn main() -> ExitCode {
    sanitize_environment();
    let args: Vec<String> = std::env::args().skip(1).collect();
    let cmd = match parse_helper_argv(&args) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("{{\"event\":\"error\",\"message\":{:?}}}", e.to_string());
            return ExitCode::from(2);
        }
    };

    match cmd {
        HelperSubcommand::DryRunValidate { .. } => ExitCode::SUCCESS,
        _ => {
            eprintln!("{{\"event\":\"error\",\"message\":\"backend execution wired in Stage 2\"}}");
            ExitCode::from(3)
        }
    }
}
