# BANYUX App Hub Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Build **BANYUX App Hub** (`org.banyux.AppHub`, `v0.1.0`, `GPL-3.0-or-later`), a lightweight, zero-server, zero-daemon native **Rust + GTK4/libadwaita** Linux application store frontend combining BANYUX's curated catalog (`catalog/apps.json`) with live **Flatpak**, **APT** (Ubuntu/BANYUX OS), and official **Pacman** (Arch Linux) backends while keeping the OS package managers as the sole source of truth.

**Architecture:** Two lean binaries share one Rust library (`banyux_app_hub`): an unprivileged GTK4 + `libadwaita` (`v1_5`-capped) desktop GUI (`banyux-app-hub`) and a stateless, shell-free PolicyKit helper (`banyux-apphub-helper`, zero GTK linkage) invoked via `pkexec` exclusively for privileged `apt-get` and `pacman` mutations. Read-only metadata indexing streams local compressed package databases (`/var/lib/apt/lists`, `/var/lib/dpkg/status`, `/var/lib/flatpak/appstream/.../appstream.xml.gz`, `/var/lib/pacman/sync/*.db`, `/var/lib/pacman/local`) off the GTK main thread into versioned `(mtime, size)`-fingerprinted caches under `~/.cache/banyux-app-hub/`, while all install/remove/update mutations execute serially through a dedicated `OperationManager` worker thread streaming honest progress events (`APT::Status-Fd`, Flatpak progress, or indeterminate spinner) over channels to the UI.

**Tech Stack:** Rust (`edition = "2021"`, `rust-version = "1.78"`), `gtk4` (`0.9`, `features = ["v4_10"]`), `libadwaita` (`0.7`, `features = ["v1_5"]`), `serde` + `serde_json` + `toml`, `flate2` + `tar` + `quick-xml`, `sha2`, `libc`.

**Spec:** `/home/mukti/.gemini/antigravity/brain/28526a9d-40ef-4a12-9d21-2cc4811a3ba7/banyux-app-hub-design.md` (committed into `/home/mukti/Projects/SO/banyux-app-hub/docs/superpowers/specs/2026-12-08-banyux-app-hub-design.md` in Task 1).

## Global Constraints

- **Application Identity & License:** `BANYUX App Hub`, `org.banyux.AppHub`, binaries `banyux-app-hub` (`/usr/bin/banyux-app-hub`) and `banyux-apphub-helper` (`/usr/libexec/banyux-apphub-helper`), `GPL-3.0-or-later`, `Copyright (C) 2026 Mukutist`.
- **Ubuntu 24.04 & Arch ABI Floor:** Cap GUI crate features strictly at `gtk4` `v4_10` and `libadwaita` `v1_5` (`libadwaita-1 >= 1.5.0`); `banyux-apphub-helper` MUST NOT link `gtk4` or `libadwaita`.
- **Celeron N4020 Build & Runtime Discipline:** Run Cargo sequentially with `CARGO_BUILD_JOBS=1` (never two concurrent `cargo` processes on this 0-swap dual-core host); maintain `0` background daemons when closed and `0` periodic polling timers when idle.
- **Non-Root & Zero-Shell Security:** `banyux-app-hub` MUST immediately exit non-zero when `geteuid() == 0` (except pure read-only `--version` if needed; GUI launch as root is strictly forbidden); neither binary may ever invoke `sh -c` / `bash -c` or interpolate metadata strings into command lines; every `package_id` and `remote` is validated both in user space and inside `banyux-apphub-helper`.
- **Honest Package Manager Truth:** Never modify `/var/lib/dpkg`, `/var/lib/pacman`, or `/var/lib/flatpak` directly; never silently add Flathub or third-party repositories; never run `apt` on Arch or `pacman` on Debian/Ubuntu; never run partial-upgrade `pacman -Sy <pkg>`, `pacman -Rdd`, `pacman -Rns`, or `apt-get autoremove`; never fake progress percentages, `"Verified"` badges, compatibility claims, or offline installability.
- **Zero Production Panics & Path Leaks:** `0` `.unwrap()` and `0` `.expect()` across non-test source files (`src/**/*.rs`), `0` `cargo clippy --all-targets -- -D warnings` warnings, and `0` `"/home/"` path strings inside stripped `--release` binaries.
- **Git Discipline:** Develop inside `/home/mukti/Projects/SO/banyux-app-hub` on branch `feat/banyux-app-hub`; **do not merge to `main` or push to any remote without explicit user approval**.

## Review Focus

1. **Option-Injection & Path-Spoofing Package Identifiers (`Task 1` & `Task 2`):** Passing `--assume-yes`, `-oAPT::Update::Pre-Invoke::=id`, `../evil.deb`, or `/tmp/pkg.tar.zst` as `package_id` or `remote` must fail `validate_package_id()` / `validate_flatpak_remote()` with `AppHubError::InvalidPackageId` in both `banyux-app-hub` and `banyux-apphub-helper` before any subprocess is spawned.
2. **Ubuntu 24.04 Transitional Snap-Wrapper `.deb` Misdirection (`Task 2` & `Task 4`):** An APT `Packages` stanza whose `Depends`/`Pre-Depends` requires `snapd` or whose description denotes a transitional Snap wrapper (e.g., Ubuntu's `firefox` / `thunderbird` / `chromium-browser`) must be flagged `OriginNote::UbuntuSnapTransition`, lose default source priority to a real `Flatpak` source, and trigger explicit disclosure when inspected.
3. **Multi-Locale `appstream.xml.gz` Memory Bloat, Corrupt Disk Cache & Offline Catalog Illusion (`Task 1`, `Task 3` & `Task 4`):** Streaming a multi-megabyte `appstream.xml.gz` with dozens of `xml:lang` translations must skip non-default localized blocks in constant streaming memory; truncated/corrupt `~/.cache/banyux-app-hub/*.json` files must self-heal without crashing; and curated catalog sources absent from local backend indexes must report `SourceAvailability::UnavailableOfflineOrMissingRepo` instead of `Available`.
4. **Unsafe Mid-Commit `dpkg` / `pacman` Cancellation & Concurrent Queue Races (`Task 5`):** Cancelling a `Pending` or `Downloading` operation must terminate cleanly (`OperationStatus::Cancelled`), whereas once `APT::Status-Fd` emits `pmstatus:` (or `Pacman` enters package commit), `can_cancel` must flip to `false` and `cancel()` must return `Err(AppHubError::CancellationUnsafe)` while FIFO serialization guarantees at most 1 active mutation.
5. **Root GUI Launch, Symlink Config/Cache Clobbering & Silent Flathub Remote Mutation (`Task 1`, `Task 3` & `Task 6`):** `ensure_not_root(0)` must fail; `O_NOFOLLOW` config/cache readers & atomic writers must refuse symlink targets; and missing `flathub` remotes must never execute `flatpak remote-add` without an explicit user-confirmed `BackendMutation::ConfigureFlathub`.

---

## Planned Repository File Map (`/home/mukti/Projects/SO/banyux-app-hub`)

- `Cargo.toml`, `LICENSE`, `README.md`, `SECURITY.md`, `.gitignore`
- `catalog/apps.json` — 24 real, verified open-source Linux applications spanning all 14 canonical categories
- `resources/style.css` — BANYUX Stitch dark-slate (`#0B1220` / `#111827` / `#38BDF8`) & `.light-theme` GTK4/libadwaita stylesheet
- `src/lib.rs`, `src/error.rs` — centralized `AppHubError` and shared library exports
- `src/main.rs`, `src/app.rs` — non-root GTK4 + `libadwaita` entry point & CLI modes (`--version`, `--doctor`, `--status-json`, `--open-page`)
- `src/bin/banyux-apphub-helper.rs` — stateless PolicyKit root helper (zero GTK linkage)
- `src/security/{mod.rs, validation.rs, authorization.rs}` — strict ID/URL validators, non-root guard, Polkit command builder
- `src/config/{mod.rs, fs_safe.rs, settings.rs}` — `O_NOFOLLOW` atomic XDG config & corruption-tolerant settings store
- `src/catalog/{mod.rs, schema.rs, validation.rs, loader.rs, cache.rs}` — curated catalog schema, 14 categories, validator, optional static HTTPS refresh, and versioned JSON disk cache
- `src/package/{mod.rs, model.rs, backend.rs, apt.rs, flatpak.rs, pacman.rs, operation.rs, manager.rs}` — `PackageBackend` trait, 3 backend implementations, and serialized `OperationManager`
- `src/search/{mod.rs, merger.rs, ranking.rs, engine.rs}` — hybrid deduplicating merger, source priority selector, and 7-tier in-memory search engine
- `src/ui/{mod.rs, widgets.rs, home.rs, search.rs, categories.rs, app_details.rs, installed.rs, updates.rs, queue.rs, settings.rs}` — 8 native GTK4/libadwaita store views
- `data/org.banyux.AppHub.desktop`, `data/icons/hicolor/**`, `packaging/polkit/org.banyux.AppHub.policy`, `packaging/arch/PKGBUILD`, `packaging/debian/{control,copyright}`, `scripts/{install.sh,uninstall.sh,build-deb.sh,build-release-assets.sh}`
- `docs/{architecture.md,catalog-schema.md,package-backends.md,security.md,installation-flow.md,offline-behavior.md,resource-budget.md,roadmap.md}`
- `tests/stage1_..stage7_*_tests.rs`

---

### Task 1: Workspace Scaffold, Safe XDG Config/Cache, Strict Security Validators, Curated Catalog (`catalog/apps.json`) & Stateless Helper Skeleton (Stage 1 Core)

**Files:**
- Create: `/home/mukti/Projects/SO/banyux-app-hub/{Cargo.toml, .gitignore, LICENSE}`
- Create: `docs/superpowers/specs/2026-12-08-banyux-app-hub-design.md`
- Create: `docs/superpowers/plans/2026-12-08-banyux-app-hub-plan.md`
- Create: `catalog/apps.json`
- Create: `src/{lib.rs, error.rs}`
- Create: `src/security/{mod.rs, validation.rs, authorization.rs}`
- Create: `src/config/{mod.rs, fs_safe.rs, settings.rs}`
- Create: `src/catalog/{mod.rs, schema.rs, validation.rs, loader.rs, cache.rs}`
- Create: `src/bin/banyux-apphub-helper.rs`
- Test: `tests/stage1_catalog_config_and_security_tests.rs`

**Interfaces:**
- Consumes: none (foundational workspace task).
- Produces:
  - `error::AppHubError` (`RootForbidden`, `InvalidPackageId(String)`, `InvalidRemoteName(String)`, `InvalidUrl(String)`, `InvalidCatalog(String)`, `UnsupportedCatalogSchema(u32)`, `UnsafePath(String)`, `BackendUnavailable(String)`, `AuthorizationFailed(String)`, `NetworkError(String)`, `TransactionFailed { backend: String, exit_code: Option<i32>, stderr: String }`, `CancellationUnsafe`, `Cancelled`, `Io(String)`)
  - `package_id_kind`: `security::validation::{IdDomain, ensure_not_root(euid: u32) -> Result<(), AppHubError>, validate_package_id(domain: IdDomain, raw: &str) -> Result<(), AppHubError>, validate_flatpak_remote(raw: &str) -> Result<(), AppHubError>, validate_https_url(raw: &str) -> Result<(), AppHubError>, sanitize_display_text(raw: &str) -> String}`
  - `security::authorization::{HelperSubcommand, parse_helper_argv(args: &[String]) -> Result<HelperSubcommand, AppHubError>, build_pkexec_helper_argv(helper_path: &Path, cmd: &HelperSubcommand) -> Vec<OsString>}`
  - `config::fs_safe::{read_regular_nofollow(path: &Path, max_bytes: usize) -> Result<Vec<u8>, AppHubError>, write_atomic_nofollow(dir: &Path, filename: &str, data: &[u8], mode: u32) -> Result<(), AppHubError>}`
  - `config::settings::{SourcePreference, ThemeMode, AppSettings, SettingsLoadReport, SettingsStore}`
  - `catalog::schema::{CATALOG_SCHEMA_VERSION, CatalogCategory, CatalogBackendTag, CatalogSourceSpec, CatalogApp, CatalogDocument}` (with `CatalogCategory::ALL` containing the exact 14 spec categories)
  - `catalog::validation::validate_catalog(doc: &CatalogDocument) -> Result<(), AppHubError>`
  - `catalog::loader::{bundled_catalog() -> Result<CatalogDocument, AppHubError>, load_effective_catalog(cache_dir: &Path) -> CatalogLoadResult}`
  - `catalog::cache::{CacheEnvelope<T>, VersionedCacheStore}` (`write_entry`, `read_entry_if_fresh`)

- [ ] **Step 1: Initialize `/home/mukti/Projects/SO/banyux-app-hub` on branch `feat/banyux-app-hub`, save spec + plan + GPLv3 `LICENSE`, scaffold `Cargo.toml`, and write failing tests in `tests/stage1_catalog_config_and_security_tests.rs`**
  - Test 1 (`bundled_catalog_parses_passes_strict_validation_and_covers_all_14_categories`): Calls `bundled_catalog()`, asserts `doc.schema_version == 1`, `doc.apps.len() >= 20`, every app has valid `https://` homepage and valid per-backend `package_id`s, and all 14 `CatalogCategory::ALL` variants have at least 1 real curated app.
  - Test 2 (`rejects_option_injection_path_traversal_and_malformed_ids_in_validator_and_helper` — **Review Focus #1**): Verifies `validate_package_id` and `banyux-apphub-helper --dry-run-validate` reject `"-y"`, `"--assume-yes"`, `"-oAPT::Update::Pre-Invoke::=id"`, `"../evil.deb"`, `"/tmp/pkg.tar.zst"`, `"bad;id"`, and `"org.SingleSegment"` (for Flatpak), while accepting `"firefox"`, `"vlc"`, `"g++"`, `"libgtk-4-1"`, and `"org.mozilla.firefox"`.
  - Test 3 (`rejects_corrupt_or_unknown_schema_catalog_and_recovers_to_bundled_catalog` — **Review Focus #3**): Writes `schema_version: 99` and truncated JSON into `remote_catalog_v1.json` and `flatpak_index_v1.json`; verifies `load_effective_catalog` falls back to `bundled_catalog()` with a warning and `VersionedCacheStore::read_entry_if_fresh` returns `None` without panicking.
  - Test 4 (`enforces_non_root_guard_and_nofollow_symlink_protection_for_settings` — **Review Focus #5**): Verifies `ensure_not_root(0)` returns `Err(AppHubError::RootForbidden)`, symlinked `settings.toml` is rejected with `Err(AppHubError::UnsafePath(_))`, and corrupt `settings.toml` backs up to `settings.toml.bak` on next atomic save.

- [ ] **Step 2: Run `CARGO_BUILD_JOBS=1 cargo test --test stage1_catalog_config_and_security_tests` to verify RED failure**

- [ ] **Step 3: Implement `error`, `security`, `config`, `catalog`, `catalog/apps.json` (24 real audited apps across all 14 categories), and `src/bin/banyux-apphub-helper.rs` skeleton**

- [ ] **Step 4: Run tests, Clippy, and formatting check to verify GREEN**
  - Run: `CARGO_BUILD_JOBS=1 cargo test --test stage1_catalog_config_and_security_tests && CARGO_BUILD_JOBS=1 cargo clippy --all-targets -- -D warnings && cargo fmt --all -- --check`
  - Expected: PASS (`4 passed; 0 failed`, `0` warnings).

- [ ] **Step 5: Commit Task 1 on `feat/banyux-app-hub`**

---

### Task 2: APT & Official Pacman Backends (Sysroot Streaming Parsers, Desktop Classifier, Ubuntu Snap-Wrapper Detector, Version Comparison & Helper Mutations) (Stage 2)

**Files:**
- Create: `src/package/{mod.rs, model.rs, backend.rs, apt.rs, pacman.rs}`
- Modify: `src/lib.rs`, `src/bin/banyux-apphub-helper.rs`
- Test: `tests/stage2_apt_and_pacman_backend_tests.rs`

**Interfaces:**
- Consumes: `AppHubError`, `IdDomain`, `validate_package_id`, `HelperSubcommand`, `VersionedCacheStore`.
- Produces:
  - `package::model::{BackendKind, PackageKind, OriginNote, InstallState, PackageRecord, PackageDetails, PackageUpdate, BackendStatus, BackendIndex, BackendMutation, ProgressPhase, ProgressUpdate, MutationOutcome, CancelToken}`
  - `package::backend::{CommandRunner, SystemCommandRunner, PackageBackend}`
  - `package::apt::{AptBackend, deb_vercmp(a: &str, b: &str) -> Ordering, parse_apt_status_fd_line(line: &str) -> Option<ProgressUpdate>}` (`AptBackend::new_host(cache_dir: PathBuf)`, `AptBackend::with_sysroot(sysroot: PathBuf, cache_dir: PathBuf, runner: Arc<dyn CommandRunner>)`)
  - `package::pacman::{PacmanBackend, alpm_vercmp(a: &str, b: &str) -> Ordering, parse_pacman_progress_line(line: &str) -> Option<ProgressUpdate>}` (`PacmanBackend::new_host(cache_dir: PathBuf)`, `PacmanBackend::with_sysroot(sysroot: PathBuf, cache_dir: PathBuf, runner: Arc<dyn CommandRunner>)`)

- [ ] **Step 1: Write failing APT sysroot, Snap-wrapper, `APT::Status-Fd`, Pacman `.tar.gz` sync/local, and live Arch host read-only tests in `tests/stage2_apt_and_pacman_backend_tests.rs`**
  - Test 1 (`apt_sysroot_indexes_packages_detects_installed_updates_classifies_desktop_vs_libs_and_flags_ubuntu_snap_wrappers` — **Review Focus #2**): Builds a realistic Ubuntu 24.04 temporary sysroot (`var/lib/dpkg/status`, `var/lib/apt/lists/archive.ubuntu.com_ubuntu_dists_noble_main_binary-amd64_Packages.gz`, `usr/share/applications/vlc.desktop`) containing `vlc` (`3.0.20-1` installed, `3.0.21-1` available), `libgtk-4-1` (`Section: libs`), `firefox` (`1:1snap1-0ubuntu5`, `Pre-Depends: snapd (>= 2.54)`, `"Transitional package - firefox -> firefox snap"`), and `htop` (`Section: utils`, no `.desktop`); asserts `vlc` is `PackageKind::DesktopApp` with 1 update, `libgtk-4-1` is `PackageKind::Library`, `firefox` has `OriginNote::UbuntuSnapTransition`, and `AptBackend::new_host` reports `is_available() == false` on this Arch Linux host.
  - Test 2 (`apt_status_fd_parser_and_mutation_runner_emit_exact_progress_and_safe_argv`): Feeds `dlstatus:1:42.5000:Retrieving file 1 of 2` and `pmstatus:vlc:75.0000:Unpacking vlc (3.0.21-1)` into `parse_apt_status_fd_line`, asserting `Downloading (Some(42.5), can_cancel=true)` and `Installing (Some(75.0), can_cancel=false)`, and verifies mock `CommandRunner` receives exact `pkexec` + helper `argv` with zero shell invocation.
  - Test 3 (`pacman_sysroot_parses_gzip_tar_sync_dbs_local_files_updates_and_prevents_partial_upgrade_flags`): Builds a synthetic `/var/lib/pacman/{sync/extra.db, local/vlc-3.0.20-1/{desc,files}}` sysroot, verifies `.desktop` ownership classifies `DesktopApp`, verifies `alpm_vercmp("1:3.0.21-1", "3.0.20-9") == Greater`, and confirms `PacmanBackend::execute_mutation` uses `pacman -S --noconfirm --needed -- vlc` (never `-Sy`) and `pacman -R --noconfirm -- vlc` (never `-Rdd`/`-Rns`).
  - Test 4 (`live_arch_host_pacman_backend_reads_real_installed_and_sync_packages_without_root`): If `/etc/arch-release` exists, runs `PacmanBackend::new_host` read-only and asserts `is_available() == true` and `list_installed()?.len() > 50`.

- [ ] **Step 2: Run `CARGO_BUILD_JOBS=1 cargo test --test stage2_apt_and_pacman_backend_tests` to verify RED failure**

- [ ] **Step 3: Implement `package::{model, backend, apt, pacman}` and complete `banyux-apphub-helper` JSONL progress streaming (`APT::Status-Fd=3` pipe + `pacman` runner)**

- [ ] **Step 4: Run Stage 1–2 tests, Clippy, and formatting check to verify GREEN**

- [ ] **Step 5: Commit Task 2 on `feat/banyux-app-hub`**

---

### Task 3: Flatpak Backend (Zero-DOM `appstream.xml.gz` Streaming Indexer, Disk Cache, Remote Inspection & Explicit Flathub Opt-In) (Stage 3)

**Files:**
- Create: `src/package/flatpak.rs`
- Modify: `src/package/mod.rs`
- Test: `tests/stage3_flatpak_backend_tests.rs`

**Interfaces:**
- Consumes: `PackageBackend`, `CommandRunner`, `VersionedCacheStore`, `validate_package_id`, `validate_flatpak_remote`, `AppHubError`.
- Produces:
  - `package::flatpak::{FlatpakBackend, FlatpakRemoteInfo, parse_appstream_xml_gzip(reader: impl BufRead, remote: &str, icons_root: Option<&Path>) -> Result<Vec<PackageRecord>, AppHubError>, parse_flatpak_progress_line(line: &str) -> Option<f32>}`

- [ ] **Step 1: Write failing Flatpak streaming XML, multi-locale skip, explicit Flathub consent, and live host Flathub index tests in `tests/stage3_flatpak_backend_tests.rs`**
  - Test 1 (`streaming_appstream_xml_gzip_extracts_desktop_apps_skips_localized_duplicates_and_resolves_local_icons` — **Review Focus #3**): Compresses a multi-component AppStream XML fixture containing `<component type="desktop-application">` (`org.blender.Blender` with 12 `xml:lang` `<description>` blocks, `<release version="5.3">`, `<screenshots>`, and local `icons/128x128/org.blender.Blender.png`) plus `<component type="runtime">` (`org.gnome.Platform`); asserts `Blender` parses with clean English description, version `"5.3"`, and `PackageKind::DesktopApp`, while `org.gnome.Platform` is `PackageKind::Runtime`.
  - Test 2 (`missing_flathub_remote_is_never_added_silently_and_requires_explicit_configure_mutation` — **Review Focus #5**): Using a mock `CommandRunner` returning zero remotes, verifies `load_index()`, `list_installed()`, and `install("org.videolan.VLC")` **never** invoke `flatpak remote-add`, returning `AppHubError::BackendUnavailable` / `RequiresFlathubRemote` until `BackendMutation::ConfigureFlathub { user_scope: true }` is explicitly executed.
  - Test 3 (`live_host_flatpak_backend_indexes_real_flathub_appstream_and_hits_fast_warm_cache`): If `/var/lib/flatpak/appstream` exists on host, indexes real Flathub metadata into a temp cache dir, asserts `> 500` desktop apps discovered with `0` network calls, and verifies second `load_index()` hits `flatpak_index_v1.json` warm cache in `< 150 ms`.

- [ ] **Step 2: Run `CARGO_BUILD_JOBS=1 cargo test --test stage3_flatpak_backend_tests` to verify RED failure**

- [ ] **Step 3: Implement `package::flatpak::FlatpakBackend`**

- [ ] **Step 4: Run Stage 1–3 tests, Clippy, and formatting check to verify GREEN**

- [ ] **Step 5: Commit Task 3 on `feat/banyux-app-hub`**

---

### Task 4: Hybrid Catalog Merger, Source Priority Policy & 7-Tier Cached Search Engine (Stage 4)

**Files:**
- Create: `src/search/{mod.rs, merger.rs, ranking.rs, engine.rs}`
- Modify: `src/lib.rs`
- Test: `tests/stage4_hybrid_merger_and_search_tests.rs`

**Interfaces:**
- Consumes: `CatalogDocument`, `CatalogCategory`, `BackendIndex`, `BackendKind`, `PackageKind`, `OriginNote`, `SourcePreference`.
- Produces:
  - `search::merger::{SourceAvailability, AppSourceOption, UnifiedAppEntry, merge_catalog_and_backends(catalog: &CatalogDocument, indices: &[BackendIndex], pref: SourcePreference) -> Vec<UnifiedAppEntry>, select_default_source(sources: &[AppSourceOption], pref: SourcePreference) -> Option<usize>}`
  - `search::ranking::{SearchScoreTier, score_entry(entry: &UnifiedAppEntry, query_norm: &str) -> Option<(SearchScoreTier, i64)>}`
  - `search::engine::{SearchFilter, SearchEngine}` (`new(entries: Vec<UnifiedAppEntry>)`, `search(&self, filter: &SearchFilter) -> Vec<&UnifiedAppEntry>`, `by_category(&self, cat: CatalogCategory) -> Vec<&UnifiedAppEntry>`, `featured(&self) -> Vec<&UnifiedAppEntry>`, `recommended(&self) -> Vec<&UnifiedAppEntry>`, `get_by_id(&self, app_id: &str) -> Option<&UnifiedAppEntry>`)

- [ ] **Step 1: Write failing merger deduplication, Snap-wrapper priority fallback, offline catalog gating, desktop-vs-all filtering, and 7-tier ranking tests in `tests/stage4_hybrid_merger_and_search_tests.rs`**
  - Test 1 (`merges_multi_source_apps_and_prefers_native_except_ubuntu_snap_transitional_wrappers` — **Review Focus #2**): Merges curated `VLC` (`apt:vlc` native + `flatpak:org.videolan.VLC`) and `Firefox` (`apt:firefox` with `OriginNote::UbuntuSnapTransition` + `flatpak:org.mozilla.firefox`) under `SourcePreference::OfficialNativeFirst`; asserts `VLC` defaults to `APT` while `Firefox` defaults to `Flatpak` and preserves both selectable sources.
  - Test 2 (`offline_unbacked_catalog_sources_are_marked_unavailable_never_installable` — **Review Focus #3**): Merges `bundled_catalog()` with empty `BackendIndex`es; asserts curated apps still appear for offline browsing (`entries.len() >= 20`), `verified_metadata` holds only on curated entries, and every source has `SourceAvailability::UnavailableInRepositories` (`is_installable() == false`).
  - Test 3 (`desktop_filter_hides_libraries_by_default_and_7_tier_ranking_is_deterministic`): Populates `SearchEngine` with curated apps, desktop repo apps, and `libgtk-4-1` (`PackageKind::Library`); verifies `include_all_packages: false` excludes `libgtk-4-1`, `include_all_packages: true` includes it, and searching `"firefox"` orders Exact Name > Exact App ID > Exact Package ID > Curated > Partial Name > Description > Other Repo Packages in `< 5 ms`.

- [ ] **Step 2: Run `CARGO_BUILD_JOBS=1 cargo test --test stage4_hybrid_merger_and_search_tests` to verify RED failure**

- [ ] **Step 3: Implement `search::{merger, ranking, engine}`**

- [ ] **Step 4: Run Stage 1–4 tests, Clippy, and formatting check to verify GREEN**

- [ ] **Step 5: Commit Task 4 on `feat/banyux-app-hub`**

---

### Task 5: Serialized Operation Manager, Honest Progress Streaming & Phase-Safe Cancellation (Stage 5)

**Files:**
- Create: `src/package/{operation.rs, manager.rs}`
- Modify: `src/package/mod.rs`
- Test: `tests/stage5_operation_manager_and_queue_tests.rs`

**Interfaces:**
- Consumes: `PackageBackend`, `BackendKind`, `BackendMutation`, `ProgressPhase`, `ProgressUpdate`, `CancelToken`, `AppHubError`.
- Produces:
  - `package::operation::{OperationId, OperationStatus, ProgressMode, OperationSnapshot, OperationEvent}` (`OperationStatus` has exact 10 spec variants: `Pending`, `Preparing`, `WaitingForAuthorization`, `Downloading`, `Installing`, `Removing`, `Updating`, `Completed`, `Failed`, `Cancelled`; `ProgressMode` is strictly `Determinate(f32)` or `Indeterminate`)
  - `package::manager::OperationManager` (`spawn(backends: Vec<Arc<dyn PackageBackend>>) -> (Self, Receiver<OperationEvent>)`, `enqueue(&self, title: String, backend: BackendKind, mutation: BackendMutation) -> Result<OperationId, AppHubError>`, `cancel(&self, id: OperationId) -> Result<(), AppHubError>`, `snapshots(&self) -> Vec<OperationSnapshot>`, `shutdown(&self)`)

- [ ] **Step 1: Write failing FIFO serialization, honest determinate/indeterminate progress, phase-gated cancellation, and auth/network failure tests in `tests/stage5_operation_manager_and_queue_tests.rs`**
  - Test 1 (`executes_queued_operations_strictly_serially_and_streams_honest_progress`): Enqueues 3 mock backend installs simultaneously; asserts maximum concurrent active backend count is `1`, progress without backend `%` stays `ProgressMode::Indeterminate` (never fabricated `50%`/`75%`), and real `dlstatus` `%` emits `ProgressMode::Determinate(42.5)`.
  - Test 2 (`cancels_pending_and_downloading_cleanly_but_blocks_cancellation_during_db_commit` — **Review Focus #4**): Enqueues Op A (paused in `Downloading`, `can_cancel = true`), Op B (`Pending`), and Op C (advances into `Installing` commit phase, `can_cancel = false`); asserts `cancel(Op B)` and `cancel(Op A)` transition to `OperationStatus::Cancelled`, whereas `cancel(Op C)` returns `Err(AppHubError::CancellationUnsafe)` and lets Op C finish `Completed`.
  - Test 3 (`propagates_polkit_denial_and_network_errors_without_claiming_installed`): Simulates `pkexec` exit code `126` (`AuthorizationFailed`) and mirror `404` (`NetworkError`); asserts operation ends `OperationStatus::Failed` with clear user-facing message and backend `InstallState` remains `NotInstalled`.

- [ ] **Step 2: Run `CARGO_BUILD_JOBS=1 cargo test --test stage5_operation_manager_and_queue_tests` to verify RED failure**

- [ ] **Step 3: Implement `package::{operation, manager}`**

- [ ] **Step 4: Run Stage 1–5 tests, Clippy, and formatting check to verify GREEN**

- [ ] **Step 5: Commit Task 5 on `feat/banyux-app-hub`**

---

### Task 6: Native GTK4 + libadwaita (`v1.5`) Application Store UI (8 Views), Headless Xvfb Lifecycle Tests, Security Audit & Celeron N4020 Benchmarks (Stages 1, 5 & 6)

**Files:**
- Create: `resources/style.css`
- Create: `src/{main.rs, app.rs}`
- Create: `src/ui/{mod.rs, widgets.rs, home.rs, search.rs, categories.rs, app_details.rs, installed.rs, updates.rs, queue.rs, settings.rs}`
- Modify: `src/lib.rs`
- Test: `tests/stage6_gtk_ui_lifecycle_tests.rs`
- Test: `tests/stage6_security_and_benchmark_tests.rs`

**Interfaces:**
- Consumes: `CatalogLoader`, `SettingsStore`, `AptBackend`, `FlatpakBackend`, `PacmanBackend`, `SearchEngine`, `OperationManager`, `ensure_not_root`.
- Produces:
  - `app::{AppPage, CliAction, parse_cli_args(args: &[String]) -> Result<CliAction, String>, render_status_json(...) -> String, run_gui(initial_page: AppPage) -> i32, active_idle_timer_count() -> usize}`
  - 8 GTK4 + `libadwaita` (`v1.5`) views inside `AdwApplicationWindow` (`org.banyux.AppHub`): `Home`, `Search` (`150 ms` one-shot debounce, paginated top-50 cards), `Categories` (14 categories + empty states), `AppDetails` (source selector, `Verified Metadata` badge only on verified curated apps, `Unknown` fallback, lazy screenshots, Install/Remove/Update confirmation), `Installed`, `Updates`, `Queue` (real/indeterminate `GtkProgressBar`, log expander, safe Cancel), and `Settings` (backend status, opt-in Flathub dialog, source policy, optional HTTPS static catalog URL, cache clear, theme mode).

- [ ] **Step 1: Write failing Xvfb GTK4/libadwaita UI lifecycle tests (`tests/stage6_gtk_ui_lifecycle_tests.rs`) and static security + empirical Celeron N4020 benchmark tests (`tests/stage6_security_and_benchmark_tests.rs`)**
  - UI Test: Under Xvfb, constructs the full `AdwApplicationWindow` backed by deterministic fixture backends, navigates through all 8 views (`Home` -> `Search` -> `Categories` -> `AppDetails` -> `Installed` -> `Updates` -> `Queue` -> `Settings`), runs a search query, switches sources on a multi-source app, enqueues a mock install and observes Queue -> Installed transition without blocking the GTK main loop, and verifies `active_idle_timer_count() == 0`.
  - Security & Benchmark Test: Statically audits all `src/**/*.rs` files for `0` `.unwrap()`, `0` `.expect(`, `0` `"sh"`/`"bash"` `-c` invocations, and `0` hardcoded `"/home/"` literals; verifies `banyux-app-hub` refuses `euid == 0` (**Review Focus #5**); and measures & prints real Celeron N4020 catalog load (`ms`), live host Flatpak+Pacman index load (`ms`), 5,000-entry search latency (`us`), and process `VmRSS`/`RssAnon` (`MiB`).

- [ ] **Step 2: Run tests to verify RED failure**

- [ ] **Step 3: Implement `resources/style.css`, `src/ui/*`, `src/app.rs`, and `src/main.rs`**

- [ ] **Step 4: Run headless Xvfb GTK4 tests, security/benchmark suite, Clippy, and formatting check to verify GREEN**
  - Run: `GDK_BACKEND=x11 GSK_RENDERER=cairo GTK_A11Y=none NO_AT_BRIDGE=1 CARGO_BUILD_JOBS=1 dbus-run-session -- xvfb-run -a -s "-noreset -screen 0 1280x800x24" cargo test --test stage6_gtk_ui_lifecycle_tests && CARGO_BUILD_JOBS=1 cargo test --test stage6_security_and_benchmark_tests -- --nocapture && CARGO_BUILD_JOBS=1 cargo clippy --all-targets -- -D warnings && cargo fmt --all -- --check`
  - Expected: PASS with printed empirical Celeron N4020 benchmark metrics and `0` warnings.

- [ ] **Step 5: Commit Task 6 on `feat/banyux-app-hub`**

---

### Task 7: Linux Packaging (`PKGBUILD`, `.deb`, `.tar.gz`, `install.sh`, Polkit Policy, Desktop Entry, Icons), Control Center Contract & Full Documentation (Stage 7)

**Files:**
- Create: `data/org.banyux.AppHub.desktop`
- Create: `data/icons/hicolor/scalable/apps/org.banyux.AppHub.svg` and `data/icons/hicolor/{16x16,24x24,32x32,48x48,64x64,128x128,256x256,512x512}/apps/org.banyux.AppHub.png`
- Create: `packaging/polkit/org.banyux.AppHub.policy`
- Create: `packaging/arch/PKGBUILD`
- Create: `packaging/debian/{control, copyright}`
- Create: `scripts/{install.sh, uninstall.sh, build-deb.sh, build-release-assets.sh}`
- Create: `README.md`, `SECURITY.md`, `docs/{architecture.md, catalog-schema.md, package-backends.md, security.md, installation-flow.md, offline-behavior.md, resource-budget.md, roadmap.md}`
- Test: `tests/stage7_packaging_and_control_center_tests.rs`

**Interfaces:**
- Consumes: `banyux-app-hub` and `banyux-apphub-helper` release binaries, `catalog/apps.json`, `--status-json` / `--doctor` CLI.
- Produces:
  - Verified Linux installer (`scripts/install.sh` / `scripts/uninstall.sh`), Debian package (`banyux-app-hub_0.1.0_amd64.deb`), portable tarball (`banyux-app-hub-linux-amd64.tar.gz`), standalone `install.sh`, `SHA256SUMS`, Arch `PKGBUILD`, Polkit policy (`org.banyux.AppHub.policy`), and complete documentation suite.

- [ ] **Step 1: Write failing packaging, binary path-hygiene, Control Center `--status-json` contract, and documentation completeness tests in `tests/stage7_packaging_and_control_center_tests.rs`**
  - Asserts all 8 `docs/*.md` files + `README.md` (`# ⚠️ REQUIREMENTS` & `# 📦 TUTORIAL PASANG`) + `SECURITY.md` + `PKGBUILD` + `org.banyux.AppHub.policy` + `.desktop` + all 8 PNG sizes & SVG icon exist and validate (`desktop-file-validate`, valid XML policy, `banyux-apphub-helper` does not link `libgtk-4`).
  - Builds path-remapped stripped release binaries (`banyux-app-hub` + `banyux-apphub-helper`), runs `scripts/build-release-assets.sh` into a sandbox directory, verifies `.deb`, `.tar.gz`, `install.sh`, and `SHA256SUMS`, verifies `strings` contains `0` `"/home/"` paths in both binaries, tests `install.sh --prefix` + `uninstall.sh --prefix`, and verifies `banyux-app-hub --status-json` returns valid JSON matching the host's live backends.

- [ ] **Step 2: Run `CARGO_BUILD_JOBS=1 cargo test --test stage7_packaging_and_control_center_tests` to verify RED failure**

- [ ] **Step 3: Implement icons, `.desktop`, Polkit `.policy`, `PKGBUILD`, Debian packaging & release scripts, and complete honest documentation (recording real Stage 6 Celeron N4020 measurements in `docs/resource-budget.md`)**

- [ ] **Step 4: Build path-remapped release binaries and run the complete Stage 1–7 test suite, Clippy, and formatting checks**
  - Run: `CARGO_BUILD_JOBS=1 cargo test --locked && GDK_BACKEND=x11 GSK_RENDERER=cairo GTK_A11Y=none NO_AT_BRIDGE=1 CARGO_BUILD_JOBS=1 dbus-run-session -- xvfb-run -a -s "-noreset -screen 0 1280x800x24" cargo test --locked --test stage6_gtk_ui_lifecycle_tests && CARGO_BUILD_JOBS=1 cargo clippy --all-targets -- -D warnings && cargo fmt --all -- --check`
  - Expected: 100% tests passing, `0` warnings, clean `.deb` + `.tar.gz` + `PKGBUILD` verified.

- [ ] **Step 5: Commit Task 7 on `feat/banyux-app-hub` (stopping before merge/push per user rule)**
