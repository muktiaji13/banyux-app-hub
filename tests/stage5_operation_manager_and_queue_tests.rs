// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Mukutist

use banyux_app_hub::error::AppHubError;
use banyux_app_hub::package::backend::PackageBackend;
use banyux_app_hub::package::manager::OperationManager;
use banyux_app_hub::package::model::{
    BackendIndex, BackendKind, BackendMutation, BackendStatus, CancelToken, InstallState,
    MutationOutcome, OriginNote, PackageDetails, PackageKind, PackageRecord, PackageUpdate,
    ProgressPhase, ProgressUpdate,
};
use banyux_app_hub::package::operation::{OperationEvent, OperationStatus, ProgressMode};
use std::collections::HashSet;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::thread;
use std::time::Duration;

struct ScriptedBackend {
    kind: BackendKind,
    active_now: AtomicUsize,
    max_concurrent: AtomicUsize,
    installed: Mutex<HashSet<String>>,
    gate: Arc<(Mutex<Option<String>>, Condvar)>,
}

impl ScriptedBackend {
    fn new(kind: BackendKind) -> Self {
        Self {
            kind,
            active_now: AtomicUsize::new(0),
            max_concurrent: AtomicUsize::new(0),
            installed: Mutex::new(HashSet::new()),
            gate: Arc::new((Mutex::new(None), Condvar::new())),
        }
    }

    fn release_gate(&self, tag: &str) {
        let (lock, cvar) = &*self.gate;
        *lock.lock().unwrap() = Some(tag.to_string());
        cvar.notify_all();
    }

    fn is_pkg_installed(&self, pkg: &str) -> bool {
        self.installed.lock().unwrap().contains(pkg)
    }
}

impl PackageBackend for ScriptedBackend {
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
            configured_sources: vec!["noble-main".to_string()],
            requires_setup_note: None,
        }
    }

    fn load_index(&self) -> Result<BackendIndex, AppHubError> {
        let inst = self.installed.lock().unwrap();
        let packages = inst
            .iter()
            .map(|id| PackageRecord {
                backend: self.kind,
                package_id: id.clone(),
                app_id: None,
                display_name: id.clone(),
                summary: "summary".to_string(),
                description: "desc".to_string(),
                version: "1.0".to_string(),
                repository: "noble-main".to_string(),
                license: None,
                homepage: None,
                developer: None,
                categories: Vec::new(),
                icon_name: None,
                icon_path: None,
                screenshots: Vec::new(),
                download_size_bytes: None,
                installed_size_bytes: None,
                dependencies: Vec::new(),
                kind: PackageKind::DesktopApp,
                origin_note: OriginNote::None,
                install_state: InstallState::Installed {
                    version: "1.0".to_string(),
                },
                user_scope: false,
            })
            .collect();
        Ok(BackendIndex {
            backend: Some(self.kind),
            packages,
            configured_sources: vec!["noble-main".to_string()],
        })
    }

    fn list_installed(&self) -> Result<Vec<PackageRecord>, AppHubError> {
        Ok(self.load_index()?.packages)
    }

    fn list_updates(&self) -> Result<Vec<PackageUpdate>, AppHubError> {
        Ok(Vec::new())
    }

    fn get_details(&self, _package_id: &str) -> Result<Option<PackageDetails>, AppHubError> {
        Ok(None)
    }

    fn execute_mutation(
        &self,
        op: BackendMutation,
        cancel: &CancelToken,
        progress: &mut dyn FnMut(ProgressUpdate),
    ) -> Result<MutationOutcome, AppHubError> {
        let cur = self.active_now.fetch_add(1, Ordering::SeqCst) + 1;
        let _ = self.max_concurrent.fetch_max(cur, Ordering::SeqCst);

        let result = (|| {
            let pkg = match &op {
                BackendMutation::Install { package_id, .. } => package_id.clone(),
                BackendMutation::Remove { package_id, .. } => package_id.clone(),
                BackendMutation::UpdateOne { package_id, .. } => package_id.clone(),
                _ => "all".to_string(),
            };

            if pkg == "auth-deny" {
                return Err(AppHubError::AuthorizationFailed(
                    "Polkit dismissed".to_string(),
                ));
            }
            if pkg == "net-fail" {
                return Err(AppHubError::NetworkError("Mirror 404".to_string()));
            }

            if pkg == "pause-download" {
                progress(ProgressUpdate {
                    phase: ProgressPhase::Downloading,
                    percent: Some(25.0),
                    message: "Downloading archive".to_string(),
                    can_cancel: true,
                });
                for _ in 0..80 {
                    if cancel.is_cancelled() {
                        return Err(AppHubError::Cancelled);
                    }
                    thread::sleep(Duration::from_millis(10));
                }
            } else if pkg == "pause-commit" {
                progress(ProgressUpdate {
                    phase: ProgressPhase::Installing,
                    percent: Some(80.0),
                    message: "Unpacking into dpkg database".to_string(),
                    can_cancel: false,
                });
                let (lock, cvar) = &*self.gate;
                let mut g = lock.lock().unwrap();
                while g.as_deref() != Some("finish-commit") {
                    g = cvar.wait_timeout(g, Duration::from_millis(50)).unwrap().0;
                }
            } else {
                progress(ProgressUpdate {
                    phase: ProgressPhase::Preparing,
                    percent: None,
                    message: "Resolving dependencies".to_string(),
                    can_cancel: true,
                });
                thread::sleep(Duration::from_millis(15));
                progress(ProgressUpdate {
                    phase: ProgressPhase::Downloading,
                    percent: Some(42.5),
                    message: "Downloading package".to_string(),
                    can_cancel: true,
                });
                thread::sleep(Duration::from_millis(15));
                progress(ProgressUpdate {
                    phase: ProgressPhase::Installing,
                    percent: None,
                    message: "Installing package".to_string(),
                    can_cancel: false,
                });
            }

            self.installed.lock().unwrap().insert(pkg.clone());
            Ok(MutationOutcome {
                summary: format!("Installed {pkg}"),
                log_lines: vec![format!("ok {pkg}")],
            })
        })();

        self.active_now.fetch_sub(1, Ordering::SeqCst);
        result
    }
}

#[test]
fn executes_queued_operations_strictly_serially_and_streams_honest_progress() {
    let backend = Arc::new(ScriptedBackend::new(BackendKind::Apt));
    let (mgr, rx) = OperationManager::spawn(vec![backend.clone()]);

    let id1 = mgr
        .enqueue(
            "Install VLC".to_string(),
            BackendKind::Apt,
            BackendMutation::Install {
                package_id: "vlc".to_string(),
                remote: None,
                user_scope: false,
            },
        )
        .unwrap();
    let id2 = mgr
        .enqueue(
            "Install Geany".to_string(),
            BackendKind::Apt,
            BackendMutation::Install {
                package_id: "geany".to_string(),
                remote: None,
                user_scope: false,
            },
        )
        .unwrap();
    let id3 = mgr
        .enqueue(
            "Install GIMP".to_string(),
            BackendKind::Apt,
            BackendMutation::Install {
                package_id: "gimp".to_string(),
                remote: None,
                user_scope: false,
            },
        )
        .unwrap();

    let mut saw_indeterminate = false;
    let mut saw_exact_42_5 = false;
    let mut completed_ids = HashSet::new();

    while completed_ids.len() < 3 {
        let evt = rx
            .recv_timeout(Duration::from_secs(5))
            .expect("receive event");
        if let OperationEvent::Updated(snap) = evt {
            match snap.progress {
                ProgressMode::Indeterminate => saw_indeterminate = true,
                ProgressMode::Determinate(p) if (p - 42.5).abs() < 0.01 => saw_exact_42_5 = true,
                ProgressMode::Determinate(p) => {
                    assert!(
                        (p - 100.0).abs() < 0.01,
                        "progress must NEVER fabricate arbitrary percentages like 50%/75%, got {p}"
                    );
                }
            }
            if snap.status == OperationStatus::Completed {
                completed_ids.insert(snap.id);
            }
        }
    }

    assert!(
        completed_ids.contains(&id1)
            && completed_ids.contains(&id2)
            && completed_ids.contains(&id3)
    );
    assert!(
        saw_indeterminate,
        "must report Indeterminate when backend provides no %"
    );
    assert!(
        saw_exact_42_5,
        "must report exact 42.5% when backend provides 42.5%"
    );
    assert_eq!(
        backend.max_concurrent.load(Ordering::SeqCst),
        1,
        "OperationManager must serialize conflicting backend operations (max_concurrent == 1)"
    );

    mgr.shutdown();
}

#[test]
fn cancels_pending_and_downloading_cleanly_but_blocks_cancellation_during_db_commit() {
    let backend = Arc::new(ScriptedBackend::new(BackendKind::Apt));
    let (mgr, rx) = OperationManager::spawn(vec![backend.clone()]);

    let op_a = mgr
        .enqueue(
            "Download Op A".to_string(),
            BackendKind::Apt,
            BackendMutation::Install {
                package_id: "pause-download".to_string(),
                remote: None,
                user_scope: false,
            },
        )
        .unwrap();
    let op_b = mgr
        .enqueue(
            "Pending Op B".to_string(),
            BackendKind::Apt,
            BackendMutation::Install {
                package_id: "pending-pkg".to_string(),
                remote: None,
                user_scope: false,
            },
        )
        .unwrap();

    // Cancel Pending Op B immediately before it starts
    mgr.cancel(op_b).expect("cancel pending op_b");

    // Wait until Op A enters Downloading
    loop {
        let evt = rx.recv_timeout(Duration::from_secs(3)).unwrap();
        if let OperationEvent::Updated(s) = evt {
            if s.id == op_a && s.status == OperationStatus::Downloading {
                break;
            }
        }
    }
    mgr.cancel(op_a).expect("cancel downloading op_a");

    // Wait until Op A transitions to Cancelled
    loop {
        let evt = rx.recv_timeout(Duration::from_secs(3)).unwrap();
        if let OperationEvent::Updated(s) = evt {
            if s.id == op_a && s.status == OperationStatus::Cancelled {
                break;
            }
        }
    }
    assert!(!backend.is_pkg_installed("pause-download"));
    assert!(!backend.is_pkg_installed("pending-pkg"));

    // Enqueue Op C which enters non-cancellable Installing DB commit phase
    let op_c = mgr
        .enqueue(
            "Commit Op C".to_string(),
            BackendKind::Apt,
            BackendMutation::Install {
                package_id: "pause-commit".to_string(),
                remote: None,
                user_scope: false,
            },
        )
        .unwrap();

    loop {
        let evt = rx.recv_timeout(Duration::from_secs(3)).unwrap();
        if let OperationEvent::Updated(s) = evt {
            if s.id == op_c && s.status == OperationStatus::Installing && !s.can_cancel {
                break;
            }
        }
    }

    assert_eq!(
        mgr.cancel(op_c),
        Err(AppHubError::CancellationUnsafe),
        "Cancelling active dpkg/pacman database commit must be blocked"
    );

    backend.release_gate("finish-commit");
    loop {
        let evt = rx.recv_timeout(Duration::from_secs(3)).unwrap();
        if let OperationEvent::Updated(s) = evt {
            if s.id == op_c && s.status == OperationStatus::Completed {
                break;
            }
        }
    }
    assert!(backend.is_pkg_installed("pause-commit"));

    mgr.shutdown();
}

#[test]
fn propagates_polkit_denial_and_network_errors_without_claiming_installed() {
    let backend = Arc::new(ScriptedBackend::new(BackendKind::Apt));
    let (mgr, rx) = OperationManager::spawn(vec![backend.clone()]);

    let auth_id = mgr
        .enqueue(
            "Auth Deny".to_string(),
            BackendKind::Apt,
            BackendMutation::Install {
                package_id: "auth-deny".to_string(),
                remote: None,
                user_scope: false,
            },
        )
        .unwrap();
    let net_id = mgr
        .enqueue(
            "Net Fail".to_string(),
            BackendKind::Apt,
            BackendMutation::Install {
                package_id: "net-fail".to_string(),
                remote: None,
                user_scope: false,
            },
        )
        .unwrap();

    let mut failed_msgs = Vec::new();
    while failed_msgs.len() < 2 {
        let evt = rx.recv_timeout(Duration::from_secs(3)).unwrap();
        if let OperationEvent::Updated(s) = evt {
            if (s.id == auth_id || s.id == net_id) && s.status == OperationStatus::Failed {
                failed_msgs.push(s.error.unwrap_or_default());
            }
        }
    }

    assert!(failed_msgs.iter().any(|m| m.contains("Polkit")));
    assert!(failed_msgs.iter().any(|m| m.contains("Mirror 404")));
    assert!(!backend.is_pkg_installed("auth-deny"));
    assert!(!backend.is_pkg_installed("net-fail"));

    mgr.shutdown();
}
