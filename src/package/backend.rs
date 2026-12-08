// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Mukutist

use crate::error::AppHubError;
use crate::package::model::{
    BackendIndex, BackendKind, BackendMutation, BackendStatus, CancelToken, MutationOutcome,
    PackageDetails, PackageRecord, PackageUpdate, ProgressPhase, ProgressUpdate,
};
use serde::{Deserialize, Serialize};
use std::ffi::OsString;
use std::io::{BufRead, BufReader};
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "event", rename_all = "snake_case")]
pub enum HelperJsonEvent {
    Phase {
        phase: ProgressPhase,
        percent: Option<f32>,
        can_cancel: bool,
        detail: String,
    },
    Log {
        line: String,
    },
    Error {
        message: String,
    },
}

#[derive(Debug, Clone)]
pub struct CommandOutput {
    pub exit_code: Option<i32>,
    pub stdout: String,
    pub stderr: String,
}

pub trait CommandRunner: Send + Sync {
    fn run_streaming(
        &self,
        program: &str,
        args: &[OsString],
        cancel: &CancelToken,
        on_line: &mut dyn FnMut(&str),
    ) -> Result<CommandOutput, AppHubError>;
}

#[derive(Debug, Default, Clone)]
pub struct SystemCommandRunner;

impl CommandRunner for SystemCommandRunner {
    fn run_streaming(
        &self,
        program: &str,
        args: &[OsString],
        cancel: &CancelToken,
        on_line: &mut dyn FnMut(&str),
    ) -> Result<CommandOutput, AppHubError> {
        if cancel.is_cancelled() {
            return Err(AppHubError::Cancelled);
        }

        let mut child = Command::new(program)
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| AppHubError::Io(format!("Failed to spawn '{program}': {e}")))?;

        let pid = child.id();
        let stdout_pipe = child.stdout.take();
        let stderr_pipe = child.stderr.take();

        let (tx, rx) = mpsc::channel::<(bool, String)>();
        let tx_err = tx.clone();

        let out_handle = stdout_pipe.map(|pipe| {
            thread::spawn(move || {
                let reader = BufReader::new(pipe);
                for line in reader.lines().map_while(Result::ok) {
                    if tx.send((false, line)).is_err() {
                        break;
                    }
                }
            })
        });

        let err_handle = stderr_pipe.map(|pipe| {
            thread::spawn(move || {
                let reader = BufReader::new(pipe);
                for line in reader.lines().map_while(Result::ok) {
                    if tx_err.send((true, line)).is_err() {
                        break;
                    }
                }
            })
        });

        let mut stdout_lines = Vec::new();
        let mut stderr_lines = Vec::new();
        let mut sent_sigterm = false;

        loop {
            if cancel.is_cancelled() && !sent_sigterm {
                sent_sigterm = true;
                if let Ok(raw_pid) = i32::try_from(pid) {
                    // SAFETY: sending SIGTERM to our direct child PID.
                    unsafe {
                        let _ = libc::kill(raw_pid, libc::SIGTERM);
                    }
                }
            }

            match rx.recv_timeout(Duration::from_millis(40)) {
                Ok((is_err, line)) => {
                    on_line(&line);
                    if is_err {
                        stderr_lines.push(line);
                    } else {
                        stdout_lines.push(line);
                    }
                }
                Err(mpsc::RecvTimeoutError::Timeout) => {
                    if let Ok(Some(_)) = child.try_wait() {
                        while let Ok((is_err, line)) = rx.try_recv() {
                            on_line(&line);
                            if is_err {
                                stderr_lines.push(line);
                            } else {
                                stdout_lines.push(line);
                            }
                        }
                        break;
                    }
                }
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
            }
        }

        if let Some(h) = out_handle {
            let _ = h.join();
        }
        if let Some(h) = err_handle {
            let _ = h.join();
        }

        let status = child
            .wait()
            .map_err(|e| AppHubError::Io(format!("Failed waiting on '{program}': {e}")))?;

        if cancel.is_cancelled() {
            return Err(AppHubError::Cancelled);
        }

        Ok(CommandOutput {
            exit_code: status.code(),
            stdout: stdout_lines.join("\n"),
            stderr: stderr_lines.join("\n"),
        })
    }
}

pub fn classify_helper_exit(
    backend_label: &str,
    out: CommandOutput,
    collected_logs: Vec<String>,
) -> Result<MutationOutcome, AppHubError> {
    match out.exit_code {
        Some(0) => Ok(MutationOutcome {
            summary: format!("{backend_label} transaction completed successfully."),
            log_lines: collected_logs,
        }),
        Some(126) | Some(127) => Err(AppHubError::AuthorizationFailed(
            "PolicyKit authentication was dismissed or denied.".to_string(),
        )),
        code => {
            let combined = format!("{}\n{}", out.stderr, out.stdout);
            let lower = combined.to_ascii_lowercase();
            if lower.contains("temporary failure resolving")
                || lower.contains("failed to fetch")
                || lower.contains("failed retrieving file")
                || lower.contains("could not resolve host")
                || lower.contains("returned error: 404")
            {
                return Err(AppHubError::NetworkError(combined.trim().to_string()));
            }
            Err(AppHubError::TransactionFailed {
                backend: backend_label.to_string(),
                exit_code: code,
                stderr: combined.trim().to_string(),
            })
        }
    }
}

pub trait PackageBackend: Send + Sync {
    fn kind(&self) -> BackendKind;
    fn is_available(&self) -> bool;
    fn status_summary(&self) -> BackendStatus;
    fn load_index(&self) -> Result<BackendIndex, AppHubError>;
    fn list_installed(&self) -> Result<Vec<PackageRecord>, AppHubError>;
    fn list_updates(&self) -> Result<Vec<PackageUpdate>, AppHubError>;
    fn get_details(&self, package_id: &str) -> Result<Option<PackageDetails>, AppHubError>;
    fn execute_mutation(
        &self,
        op: BackendMutation,
        cancel: &CancelToken,
        progress: &mut dyn FnMut(ProgressUpdate),
    ) -> Result<MutationOutcome, AppHubError>;
}
