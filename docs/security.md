# Security Architecture

## Threat Model & Defenses

| Threat | Defense Implemented |
|---|---|
| Option injection via catalog or query (`--assume-yes`, `-oAPT::Update::Pre-Invoke::=...`) | `validate_package_id()` rejects leading `-`, `.`, `/`, `\`, whitespace, control chars, and invalid charset in both GUI and `banyux-apphub-helper`. |
| Arbitrary shell injection (`;`, `$()`, backticks) | `Command::new(program).args(argv)` used exclusively; zero `sh -c` or `bash -c` anywhere in codebase (enforced by static test audit). |
| Privilege escalation via malicious environment (`LD_PRELOAD`, `PATH`, `PYTHONPATH`) | `banyux-apphub-helper` scrubs environment variables on startup and pins `PATH=/usr/sbin:/usr/bin:/sbin:/bin`, `DEBIAN_FRONTEND=noninteractive`. |
| Running GUI as `root` | `ensure_not_root(geteuid())` exits non-zero immediately before GTK initialization. |
| Symlink clobbering of user files | `O_NOFOLLOW` + `fstatat(AT_SYMLINK_NOFOLLOW)` atomic temp-file replacement in `src/config/fs_safe.rs`. |
| Mid-commit package database corruption | `OperationManager::cancel()` returns `Err(AppHubError::CancellationUnsafe)` once `dpkg` (`pmstatus:`) or `pacman` enters package commit phase. |
