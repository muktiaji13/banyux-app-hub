// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Mukutist
//
// Stateless PolicyKit helper for BANYUX App Hub (org.banyux.AppHub).
// Zero GTK4/libadwaita linkage, zero shell execution, strict package ID re-validation.

use banyux_app_hub::package::apt::parse_apt_status_fd_line;
use banyux_app_hub::package::backend::HelperJsonEvent;
use banyux_app_hub::package::pacman::{build_pacman_direct_argv, parse_pacman_progress_line};
use banyux_app_hub::security::authorization::{parse_helper_argv, HelperSubcommand};
use std::io::{BufRead, BufReader};
use std::path::Path;
use std::process::{Command, ExitCode, Stdio};
use std::sync::mpsc;
use std::thread;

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

fn emit_json(evt: &HelperJsonEvent) {
    if let Ok(line) = serde_json::to_string(evt) {
        println!("{line}");
    }
}

fn run_subprocess(program: &str, args: &[String], is_apt: bool) -> Result<i32, String> {
    let mut child = Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("Failed to spawn {program}: {e}"))?;

    let (tx, rx) = mpsc::channel::<String>();
    let tx_err = tx.clone();

    let out_h = child.stdout.take().map(|p| {
        thread::spawn(move || {
            for l in BufReader::new(p).lines().map_while(Result::ok) {
                if tx.send(l).is_err() {
                    break;
                }
            }
        })
    });
    let err_h = child.stderr.take().map(|p| {
        thread::spawn(move || {
            for l in BufReader::new(p).lines().map_while(Result::ok) {
                if tx_err.send(l).is_err() {
                    break;
                }
            }
        })
    });

    while let Ok(line) = rx.recv() {
        let parsed = if is_apt {
            parse_apt_status_fd_line(&line)
        } else {
            parse_pacman_progress_line(&line)
        };
        if let Some(u) = parsed {
            emit_json(&HelperJsonEvent::Phase {
                phase: u.phase,
                percent: u.percent,
                can_cancel: u.can_cancel,
                detail: u.message,
            });
        } else {
            emit_json(&HelperJsonEvent::Log { line });
        }
    }

    if let Some(h) = out_h {
        let _ = h.join();
    }
    if let Some(h) = err_h {
        let _ = h.join();
    }

    let st = child
        .wait()
        .map_err(|e| format!("Failed waiting on {program}: {e}"))?;
    Ok(st.code().unwrap_or(1))
}

fn ensure_debian_host() -> Result<(), String> {
    if Path::new("/etc/debian_version").is_file() && Path::new("/usr/bin/apt-get").is_file() {
        Ok(())
    } else {
        Err("APT operations are rejected on non-Debian/Ubuntu hosts.".to_string())
    }
}

fn ensure_arch_host() -> Result<(), String> {
    if Path::new("/etc/arch-release").is_file() && Path::new("/usr/bin/pacman").is_file() {
        Ok(())
    } else {
        Err("Pacman operations are rejected on non-Arch hosts.".to_string())
    }
}

fn main() -> ExitCode {
    sanitize_environment();
    let args: Vec<String> = std::env::args().skip(1).collect();
    let cmd = match parse_helper_argv(&args) {
        Ok(c) => c,
        Err(e) => {
            emit_json(&HelperJsonEvent::Error {
                message: e.to_string(),
            });
            return ExitCode::from(2);
        }
    };

    let exec_res = match cmd {
        HelperSubcommand::DryRunValidate { .. } => return ExitCode::SUCCESS,
        HelperSubcommand::AptRefresh => ensure_debian_host().and_then(|()| {
            run_subprocess(
                "/usr/bin/apt-get",
                &[
                    "update".to_string(),
                    "-o".to_string(),
                    "APT::Status-Fd=1".to_string(),
                ],
                true,
            )
        }),
        HelperSubcommand::AptInstall(pkg) => ensure_debian_host().and_then(|()| {
            run_subprocess(
                "/usr/bin/apt-get",
                &[
                    "install".to_string(),
                    "-y".to_string(),
                    "-o".to_string(),
                    "Dpkg::Use-Pty=0".to_string(),
                    "-o".to_string(),
                    "APT::Status-Fd=1".to_string(),
                    "--".to_string(),
                    pkg,
                ],
                true,
            )
        }),
        HelperSubcommand::AptRemove(pkg) => ensure_debian_host().and_then(|()| {
            run_subprocess(
                "/usr/bin/apt-get",
                &[
                    "remove".to_string(),
                    "-y".to_string(),
                    "-o".to_string(),
                    "Dpkg::Use-Pty=0".to_string(),
                    "-o".to_string(),
                    "APT::Status-Fd=1".to_string(),
                    "--".to_string(),
                    pkg,
                ],
                true,
            )
        }),
        HelperSubcommand::AptUpgradeOne(pkg) => ensure_debian_host().and_then(|()| {
            run_subprocess(
                "/usr/bin/apt-get",
                &[
                    "install".to_string(),
                    "--only-upgrade".to_string(),
                    "-y".to_string(),
                    "-o".to_string(),
                    "Dpkg::Use-Pty=0".to_string(),
                    "-o".to_string(),
                    "APT::Status-Fd=1".to_string(),
                    "--".to_string(),
                    pkg,
                ],
                true,
            )
        }),
        HelperSubcommand::AptUpgradeAll => ensure_debian_host().and_then(|()| {
            run_subprocess(
                "/usr/bin/apt-get",
                &[
                    "upgrade".to_string(),
                    "-y".to_string(),
                    "-o".to_string(),
                    "Dpkg::Use-Pty=0".to_string(),
                    "-o".to_string(),
                    "APT::Status-Fd=1".to_string(),
                ],
                true,
            )
        }),
        HelperSubcommand::PacmanInstall(pkg) => ensure_arch_host().and_then(|()| {
            let mut a = build_pacman_direct_argv("pacman-install", Some(&pkg));
            a.insert(1, "--noprogressbar".to_string());
            run_subprocess("/usr/bin/pacman", &a, false)
        }),
        HelperSubcommand::PacmanRemove(pkg) => ensure_arch_host().and_then(|()| {
            let mut a = build_pacman_direct_argv("pacman-remove", Some(&pkg));
            a.insert(1, "--noprogressbar".to_string());
            run_subprocess("/usr/bin/pacman", &a, false)
        }),
        HelperSubcommand::PacmanSyncUpgrade => ensure_arch_host().and_then(|()| {
            let mut a = build_pacman_direct_argv("pacman-sync-upgrade", None);
            a.push("--noprogressbar".to_string());
            run_subprocess("/usr/bin/pacman", &a, false)
        }),
    };

    match exec_res {
        Ok(0) => ExitCode::SUCCESS,
        Ok(code) => ExitCode::from(u8::try_from(code).unwrap_or(1)),
        Err(msg) => {
            emit_json(&HelperJsonEvent::Error { message: msg });
            ExitCode::from(1)
        }
    }
}
