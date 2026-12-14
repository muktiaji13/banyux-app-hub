// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Mukutist

pub mod app_details;
pub mod categories;
pub mod home;
pub mod installed;
pub mod queue;
pub mod search;
pub mod settings;
pub mod updates;
pub mod widgets;

use crate::app::{AppPage, APP_NAME};
use crate::catalog::cache::VersionedCacheStore;
use crate::catalog::loader::{fetch_and_cache_public_catalog, load_effective_catalog};
use crate::catalog::schema::CatalogCategory;
use crate::config::settings::{AppSettings, SettingsStore, ThemeMode};
use crate::error::AppHubError;
use crate::package::backend::PackageBackend;
use crate::package::manager::OperationManager;
use crate::package::model::{
    BackendIndex, BackendKind, BackendMutation, BackendStatus, InstallState, OriginNote,
    PackageUpdate,
};
use crate::package::operation::{OperationEvent, OperationId};
use crate::search::engine::SearchEngine;
use crate::search::merger::{merge_catalog_and_backends, AppSourceOption, UnifiedAppEntry};
use crate::security::validation::validate_https_url;
use crate::ui::app_details::AppDetailsView;
use crate::ui::categories::CategoriesView;
use crate::ui::home::HomeView;
use crate::ui::installed::InstalledView;
use crate::ui::queue::QueueView;
use crate::ui::search::SearchView;
use crate::ui::settings::SettingsView;
use crate::ui::updates::UpdatesView;
use crate::ui::widgets::show_confirm_modal;
use gtk4::glib;
use libadwaita as adw;
use libadwaita::prelude::*;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::{Rc, Weak};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

static IDLE_RECURRING_TIMER_COUNT: AtomicUsize = AtomicUsize::new(0);
const STYLE_CSS: &str = include_str!("../../resources/style.css");

pub fn current_idle_timer_count() -> usize {
    IDLE_RECURRING_TIMER_COUNT.load(Ordering::SeqCst)
}

pub fn plan_update_all_mutations(
    backends: &[Arc<dyn PackageBackend>],
    updates: &[PackageUpdate],
) -> Vec<(String, BackendKind, BackendMutation)> {
    let mut out = Vec::new();
    for b in backends {
        if !b.is_available() {
            continue;
        }
        match b.kind() {
            BackendKind::Flatpak => {
                let has_system = updates
                    .iter()
                    .any(|u| u.backend == BackendKind::Flatpak && !u.user_scope);
                let has_user = updates
                    .iter()
                    .any(|u| u.backend == BackendKind::Flatpak && u.user_scope);
                if has_system {
                    out.push((
                        "Update System Flatpaks".to_string(),
                        BackendKind::Flatpak,
                        BackendMutation::UpdateAll { user_scope: false },
                    ));
                }
                if has_user {
                    out.push((
                        "Update User Flatpaks".to_string(),
                        BackendKind::Flatpak,
                        BackendMutation::UpdateAll { user_scope: true },
                    ));
                }
            }
            other => {
                if updates.iter().any(|u| u.backend == other) {
                    out.push((
                        format!("Update All ({})", other.display_label()),
                        other,
                        BackendMutation::UpdateAll { user_scope: false },
                    ));
                }
            }
        }
    }
    out
}

fn extract_index_updates(indices: &[BackendIndex]) -> Vec<PackageUpdate> {
    let mut out = Vec::new();
    for idx in indices {
        for p in &idx.packages {
            if let InstallState::UpdateAvailable {
                installed,
                available,
            } = &p.install_state
            {
                out.push(PackageUpdate {
                    backend: p.backend,
                    package_id: p.package_id.clone(),
                    display_name: p.display_name.clone(),
                    installed_version: installed.clone(),
                    available_version: available.clone(),
                    repository: p.repository.clone(),
                    user_scope: p.user_scope,
                });
            }
        }
    }
    out
}

struct AsyncIndexPayload {
    generation: u64,
    engine: SearchEngine,
    index_updates: Vec<PackageUpdate>,
    statuses: Vec<BackendStatus>,
}

pub type RcShell = Rc<AppHubController>;

pub struct AppHubShell;

pub struct AppHubController {
    window: adw::ApplicationWindow,
    toast_overlay: adw::ToastOverlay,
    stack: gtk4::Stack,
    nav_buttons: HashMap<AppPage, gtk4::Button>,
    previous_page: Cell<AppPage>,
    backends: Vec<Arc<dyn PackageBackend>>,
    backend_statuses: RefCell<Vec<BackendStatus>>,
    settings_store: SettingsStore,
    settings: RefCell<AppSettings>,
    had_corrupt_settings: Cell<bool>,
    cache_dir: PathBuf,
    engine: RefCell<SearchEngine>,
    updates_cache: RefCell<Vec<PackageUpdate>>,
    reload_generation: Cell<u64>,
    pending_remote_update_check: Cell<bool>,
    op_manager: OperationManager,
    op_rx: RefCell<Receiver<OperationEvent>>,
    pump_active: Cell<bool>,
    home_view: HomeView,
    search_view: SearchView,
    categories_view: CategoriesView,
    details_view: AppDetailsView,
    installed_view: InstalledView,
    updates_view: UpdatesView,
    queue_view: QueueView,
    settings_view: SettingsView,
}

fn install_stylesheet() {
    if let Some(display) = gtk4::gdk::Display::default() {
        let provider = gtk4::CssProvider::new();
        provider.load_from_data(STYLE_CSS);
        gtk4::style_context_add_provider_for_display(
            &display,
            &provider,
            gtk4::STYLE_PROVIDER_PRIORITY_APPLICATION,
        );
    }
}

fn apply_theme_mode(window: &adw::ApplicationWindow, mode: ThemeMode) {
    let style_mgr = adw::StyleManager::default();
    match mode {
        ThemeMode::System => {
            style_mgr.set_color_scheme(adw::ColorScheme::Default);
            window.remove_css_class("light-theme");
        }
        ThemeMode::Dark => {
            style_mgr.set_color_scheme(adw::ColorScheme::ForceDark);
            window.remove_css_class("light-theme");
        }
        ThemeMode::Light => {
            style_mgr.set_color_scheme(adw::ColorScheme::ForceLight);
            window.add_css_class("light-theme");
        }
    }
}

impl AppHubShell {
    pub fn build_with_backends(
        app: &adw::Application,
        backends: Vec<Arc<dyn PackageBackend>>,
        settings_store: SettingsStore,
        cache_dir: PathBuf,
        initial_page: AppPage,
    ) -> Result<RcShell, AppHubError> {
        install_stylesheet();

        let settings_report = match settings_store.load() {
            Ok(rep) => rep,
            Err(e) => crate::config::settings::SettingsLoadReport {
                settings: AppSettings::default(),
                warnings: vec![format!("Settings warning ({e}); using safe defaults.")],
                had_corrupt_existing: false,
            },
        };
        let initial_settings = settings_report.settings;

        // Map window immediately from local/bundled catalog without blocking on backend DBs or network.
        let catalog_res = load_effective_catalog(&cache_dir)?;
        let initial_merged = merge_catalog_and_backends(
            &catalog_res.document,
            &[],
            initial_settings.source_preference,
        );
        let engine = SearchEngine::new(initial_merged);
        let initial_statuses: Vec<BackendStatus> = backends
            .iter()
            .map(|b| {
                let avail = b.is_available();
                BackendStatus {
                    backend: b.kind(),
                    available: avail,
                    configured_sources: Vec::new(),
                    requires_setup_note: if avail {
                        None
                    } else {
                        Some(format!(
                            "{} is not active on this host.",
                            b.kind().display_label()
                        ))
                    },
                }
            })
            .collect();
        let (op_manager, op_rx) = OperationManager::spawn(backends.clone());

        let (def_w, def_h) = gtk4::gdk::Display::default()
            .and_then(|d| d.monitors().item(0))
            .and_downcast::<gtk4::gdk::Monitor>()
            .map(|m| {
                let g = m.geometry();
                (g.width().clamp(720, 1140), g.height().clamp(480, 740))
            })
            .unwrap_or((1024, 680));

        let window = adw::ApplicationWindow::builder()
            .application(app)
            .title(APP_NAME)
            .default_width(def_w)
            .default_height(def_h)
            .resizable(true)
            .build();
        window.set_size_request(640, 440);
        window.add_css_class("banyux-apphub-window");
        apply_theme_mode(&window, initial_settings.theme);

        let weak_slot: Rc<RefCell<Weak<AppHubController>>> = Rc::new(RefCell::new(Weak::new()));

        {
            let ws_close = weak_slot.clone();
            window.connect_close_request(move |_| {
                if let Some(ctrl) = ws_close.borrow().upgrade() {
                    if ctrl.op_manager.has_non_cancellable_active() {
                        ctrl.show_toast(
                            "Wait for the active package database commit to finish before closing.",
                        );
                        return glib::Propagation::Stop;
                    }
                    ctrl.op_manager.cancel_all_cancellable();
                    ctrl.op_manager.shutdown();
                }
                glib::Propagation::Proceed
            });
        }

        let on_quick_search = {
            let ws = weak_slot.clone();
            Rc::new(move |q: String| {
                if let Some(ctrl) = ws.borrow().upgrade() {
                    let _ = ctrl.set_search_query_immediate(&q);
                    ctrl.navigate_to(AppPage::Search);
                }
            })
        };
        let on_pick_cat = {
            let ws = weak_slot.clone();
            Rc::new(move |cat: CatalogCategory| {
                if let Some(ctrl) = ws.borrow().upgrade() {
                    let _ = ctrl.select_category(cat);
                    ctrl.navigate_to(AppPage::Categories);
                }
            })
        };
        let on_open_updates = {
            let ws = weak_slot.clone();
            Rc::new(move || {
                if let Some(ctrl) = ws.borrow().upgrade() {
                    ctrl.navigate_to(AppPage::Updates);
                }
            })
        };
        let home_view = HomeView::new(on_quick_search, on_pick_cat, on_open_updates);

        let search_view = {
            let ws = weak_slot.clone();
            SearchView::new(Rc::new(move || {
                if let Some(ctrl) = ws.borrow().upgrade() {
                    ctrl.refresh_search_only();
                }
            }))
        };
        search_view.set_show_all_packages(initial_settings.show_all_packages);

        let categories_view = {
            let ws = weak_slot.clone();
            CategoriesView::new(Rc::new(move |cat| {
                if let Some(ctrl) = ws.borrow().upgrade() {
                    let _ = ctrl.select_category(cat);
                }
            }))
        };

        let details_view = {
            let ws_back = weak_slot.clone();
            let ws_inst = weak_slot.clone();
            let ws_rem = weak_slot.clone();
            let ws_upd = weak_slot.clone();
            AppDetailsView::new(
                Rc::new(move || {
                    if let Some(ctrl) = ws_back.borrow().upgrade() {
                        ctrl.navigate_to(ctrl.previous_page.get());
                    }
                }),
                Rc::new(move |entry, src| {
                    if let Some(ctrl) = ws_inst.borrow().upgrade() {
                        ctrl.prompt_and_install(entry, src);
                    }
                }),
                Rc::new(move |entry, src| {
                    if let Some(ctrl) = ws_rem.borrow().upgrade() {
                        ctrl.prompt_and_remove(entry, src);
                    }
                }),
                Rc::new(move |entry, src| {
                    if let Some(ctrl) = ws_upd.borrow().upgrade() {
                        ctrl.enqueue_update_one(
                            &entry.name,
                            src.backend,
                            &src.package_id,
                            src.user_scope,
                        );
                    }
                }),
            )
        };

        let installed_view = {
            let ws = weak_slot.clone();
            InstalledView::new(Rc::new(move || {
                if let Some(ctrl) = ws.borrow().upgrade() {
                    ctrl.refresh_installed_only();
                }
            }))
        };

        let updates_view = {
            let ws_ref = weak_slot.clone();
            let ws_all = weak_slot.clone();
            UpdatesView::new(
                Rc::new(move || {
                    if let Some(ctrl) = ws_ref.borrow().upgrade() {
                        ctrl.enqueue_refresh_metadata();
                    }
                }),
                Rc::new(move || {
                    if let Some(ctrl) = ws_all.borrow().upgrade() {
                        ctrl.prompt_and_update_all();
                    }
                }),
            )
        };

        let queue_view = QueueView::new();

        let settings_view = {
            let ws_save = weak_slot.clone();
            let ws_apt = weak_slot.clone();
            let ws_fh = weak_slot.clone();
            let ws_cat = weak_slot.clone();
            let ws_clr = weak_slot.clone();
            SettingsView::new(
                &initial_settings,
                Rc::new(move |new_cfg| {
                    if let Some(ctrl) = ws_save.borrow().upgrade() {
                        ctrl.apply_and_save_settings(new_cfg);
                    }
                }),
                Rc::new(move || {
                    if let Some(ctrl) = ws_apt.borrow().upgrade() {
                        ctrl.prompt_and_enable_banyux_apt_repo();
                    }
                }),
                Rc::new(move |user_scope| {
                    if let Some(ctrl) = ws_fh.borrow().upgrade() {
                        ctrl.prompt_and_enable_flathub(user_scope);
                    }
                }),
                Rc::new(move |url| {
                    if let Some(ctrl) = ws_cat.borrow().upgrade() {
                        ctrl.refresh_remote_catalog(&url);
                    }
                }),
                Rc::new(move || {
                    if let Some(ctrl) = ws_clr.borrow().upgrade() {
                        ctrl.clear_metadata_cache();
                    }
                }),
            )
        };

        // Persistent 196px BANYUX Left Sidebar + Non-Homogeneous Stack Layout
        let outer = gtk4::Box::new(gtk4::Orientation::Horizontal, 0);
        let sidebar = gtk4::Box::new(gtk4::Orientation::Vertical, 6);
        sidebar.set_width_request(196);
        sidebar.set_hexpand(false);
        sidebar.add_css_class("banyux-sidebar");

        let brand_box = gtk4::Box::new(gtk4::Orientation::Vertical, 2);
        brand_box.set_margin_bottom(14);
        brand_box.set_margin_start(6);
        let brand_t = gtk4::Label::new(Some("BANYUX App Hub"));
        brand_t.set_xalign(0.0);
        brand_t.add_css_class("banyux-brand-title");
        let brand_s = gtk4::Label::new(Some("Native Linux Application Store"));
        brand_s.set_xalign(0.0);
        brand_s.add_css_class("banyux-brand-sub");
        brand_box.append(&brand_t);
        brand_box.append(&brand_s);
        sidebar.append(&brand_box);

        let nav_items = [
            (AppPage::Home, "Home"),
            (AppPage::Search, "Search"),
            (AppPage::Categories, "Categories"),
            (AppPage::Installed, "Installed"),
            (AppPage::Updates, "Updates"),
            (AppPage::Queue, "Queue"),
            (AppPage::Settings, "Settings"),
        ];
        let mut nav_buttons = HashMap::new();
        for (page, title) in nav_items {
            let btn = gtk4::Button::with_label(title);
            btn.add_css_class("banyux-nav-btn");
            if let Some(lbl) = btn.child().and_then(|c| c.downcast::<gtk4::Label>().ok()) {
                lbl.set_xalign(0.0);
            }
            let ws = weak_slot.clone();
            btn.connect_clicked(move |_| {
                if let Some(ctrl) = ws.borrow().upgrade() {
                    ctrl.navigate_to(page);
                }
            });
            sidebar.append(&btn);
            nav_buttons.insert(page, btn);
        }

        let stack = gtk4::Stack::new();
        stack.set_hhomogeneous(false);
        stack.set_vhomogeneous(false);
        stack.set_hexpand(true);
        stack.set_vexpand(true);
        stack.add_css_class("banyux-canvas");
        stack.add_named(&home_view.root, Some(AppPage::Home.stack_name()));
        stack.add_named(&search_view.root, Some(AppPage::Search.stack_name()));
        stack.add_named(
            &categories_view.root,
            Some(AppPage::Categories.stack_name()),
        );
        stack.add_named(&details_view.root, Some(AppPage::AppDetails.stack_name()));
        stack.add_named(&installed_view.root, Some(AppPage::Installed.stack_name()));
        stack.add_named(&updates_view.root, Some(AppPage::Updates.stack_name()));
        stack.add_named(&queue_view.root, Some(AppPage::Queue.stack_name()));
        stack.add_named(&settings_view.root, Some(AppPage::Settings.stack_name()));

        let right_col = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
        right_col.set_hexpand(true);
        let header_bar = adw::HeaderBar::new();
        header_bar.set_show_end_title_buttons(true);
        header_bar.set_show_start_title_buttons(false);
        let header_title_lbl = gtk4::Label::new(Some(APP_NAME));
        header_title_lbl.set_ellipsize(gtk4::pango::EllipsizeMode::End);
        header_title_lbl.add_css_class("title");
        header_bar.set_title_widget(Some(&header_title_lbl));

        let fullscreen_btn = gtk4::Button::from_icon_name("view-fullscreen-symbolic");
        fullscreen_btn.set_tooltip_text(Some("Toggle Fullscreen (F11)"));
        {
            let win_fs = window.clone();
            fullscreen_btn.connect_clicked(move |_| {
                if win_fs.is_fullscreen() {
                    win_fs.unfullscreen();
                } else {
                    win_fs.fullscreen();
                }
            });
        }
        header_bar.pack_end(&fullscreen_btn);

        {
            let win_key_target = window.clone();
            let key_ctrl = gtk4::EventControllerKey::new();
            key_ctrl.connect_key_pressed(move |_, key, _, _| {
                if key == gtk4::gdk::Key::F11 {
                    if win_key_target.is_fullscreen() {
                        win_key_target.unfullscreen();
                    } else {
                        win_key_target.fullscreen();
                    }
                    glib::Propagation::Stop
                } else {
                    glib::Propagation::Proceed
                }
            });
            window.add_controller(key_ctrl);
        }

        right_col.append(&header_bar);
        right_col.append(&stack);

        outer.append(&sidebar);
        outer.append(&right_col);

        let toast_overlay = adw::ToastOverlay::new();
        toast_overlay.set_child(Some(&outer));
        window.set_content(Some(&toast_overlay));

        let ctrl = Rc::new(AppHubController {
            window,
            toast_overlay,
            stack,
            nav_buttons,
            previous_page: Cell::new(AppPage::Home),
            backends,
            backend_statuses: RefCell::new(initial_statuses),
            settings_store,
            settings: RefCell::new(initial_settings),
            had_corrupt_settings: Cell::new(settings_report.had_corrupt_existing),
            cache_dir,
            engine: RefCell::new(engine),
            updates_cache: RefCell::new(Vec::new()),
            reload_generation: Cell::new(0),
            pending_remote_update_check: Cell::new(false),
            op_manager,
            op_rx: RefCell::new(op_rx),
            pump_active: Cell::new(false),
            home_view,
            search_view,
            categories_view,
            details_view,
            installed_view,
            updates_view,
            queue_view,
            settings_view,
        });
        *weak_slot.borrow_mut() = Rc::downgrade(&ctrl);

        for warn in settings_report
            .warnings
            .into_iter()
            .chain(catalog_res.warnings)
        {
            ctrl.show_toast(&warn);
        }

        ctrl.refresh_all_views();
        ctrl.navigate_to(initial_page);
        ctrl.spawn_async_index_reload();
        Ok(ctrl)
    }
}

impl AppHubController {
    pub fn window(&self) -> adw::ApplicationWindow {
        self.window.clone()
    }

    pub fn show_toast(&self, msg: &str) {
        let toast = adw::Toast::new(msg);
        self.toast_overlay.add_toast(toast);
    }

    pub fn navigate_to(&self, page: AppPage) {
        if page != AppPage::AppDetails {
            self.previous_page.set(page);
        }
        self.stack.set_visible_child_name(page.stack_name());
        for (p, btn) in &self.nav_buttons {
            if *p == page {
                btn.add_css_class("active-nav");
            } else {
                btn.remove_css_class("active-nav");
            }
        }
    }

    pub fn current_page_name(&self) -> String {
        self.stack
            .visible_child_name()
            .map(|g| g.to_string())
            .unwrap_or_default()
    }

    pub fn set_search_query_immediate(self: &Rc<Self>, query: &str) -> usize {
        self.search_view.set_query_immediate(query);
        let open_cb = self.make_open_details_cb();
        self.search_view.refresh(&self.engine.borrow(), open_cb)
    }

    pub fn select_category(self: &Rc<Self>, cat: CatalogCategory) -> usize {
        self.categories_view.set_category(cat);
        let open_cb = self.make_open_details_cb();
        self.categories_view.refresh(&self.engine.borrow(), open_cb)
    }

    pub fn open_app_details(&self, app_id: &str) -> bool {
        let found = self.engine.borrow().get_by_id(app_id).cloned();
        if let Some(entry) = found {
            self.details_view.display_entry(&entry);
            self.navigate_to(AppPage::AppDetails);
            true
        } else {
            false
        }
    }

    pub fn select_details_source_index(&self, idx: usize) -> Option<String> {
        self.details_view
            .select_source_index(idx)
            .map(|s| format!("{}:{}", s.backend.as_str(), s.package_id))
    }

    pub fn trigger_install_selected_details_source(
        self: &Rc<Self>,
    ) -> Result<OperationId, AppHubError> {
        let Some((entry, src)) = self.details_view.current_selection() else {
            return Err(AppHubError::InvalidPackageId(
                "no application selected in details view".to_string(),
            ));
        };
        self.enqueue_mutation(
            format!("Install {} ({})", entry.name, src.backend.display_label()),
            src.backend,
            BackendMutation::Install {
                package_id: src.package_id,
                remote: Some(src.repository),
                user_scope: src.user_scope,
            },
        )
    }

    pub fn installed_visible_count(&self) -> usize {
        self.installed_view.visible_count()
    }

    pub fn updates_visible_count(&self) -> usize {
        self.updates_view.visible_count()
    }

    pub fn queue_item_count(&self) -> usize {
        self.queue_view.item_count()
    }

    pub fn shutdown(&self) {
        self.op_manager.shutdown();
    }

    fn make_open_details_cb(self: &Rc<Self>) -> Rc<dyn Fn(String)> {
        let weak = Rc::downgrade(self);
        Rc::new(move |app_id: String| {
            if let Some(ctrl) = weak.upgrade() {
                let _ = ctrl.open_app_details(&app_id);
            }
        })
    }

    fn make_remove_cb(self: &Rc<Self>) -> Rc<dyn Fn(UnifiedAppEntry, AppSourceOption)> {
        let weak = Rc::downgrade(self);
        Rc::new(move |entry, src| {
            if let Some(ctrl) = weak.upgrade() {
                ctrl.prompt_and_remove(entry, src);
            }
        })
    }

    fn refresh_search_only(self: &Rc<Self>) {
        let cb = self.make_open_details_cb();
        let _ = self.search_view.refresh(&self.engine.borrow(), cb);
    }

    fn refresh_installed_only(self: &Rc<Self>) {
        let open_cb = self.make_open_details_cb();
        let rem_cb = self.make_remove_cb();
        let _ = self
            .installed_view
            .refresh(&self.engine.borrow(), open_cb, rem_cb);
    }

    fn refresh_queue_only(self: &Rc<Self>) {
        let snaps = self.op_manager.snapshots();
        let weak = Rc::downgrade(self);
        self.queue_view.refresh(
            &snaps,
            Rc::new(move |id| {
                if let Some(ctrl) = weak.upgrade() {
                    if let Err(e) = ctrl.op_manager.cancel(id) {
                        ctrl.show_toast(&e.to_string());
                    } else {
                        ctrl.refresh_queue_only();
                    }
                }
            }),
        );
    }

    fn spawn_async_index_reload(self: &Rc<Self>) {
        let generation = self.reload_generation.get().wrapping_add(1);
        self.reload_generation.set(generation);
        let backends = self.backends.clone();
        let cache_dir = self.cache_dir.clone();
        let pref = self.settings.borrow().source_preference;

        let (tx, rx) = mpsc::channel::<AsyncIndexPayload>();
        thread::spawn(move || {
            let Ok(catalog_res) = load_effective_catalog(&cache_dir) else {
                return;
            };
            let mut indices = Vec::new();
            let mut statuses = Vec::new();
            for b in &backends {
                if b.is_available() {
                    if let Ok(idx) = b.load_index() {
                        indices.push(idx);
                    }
                }
                statuses.push(b.status_summary());
            }
            let index_updates = extract_index_updates(&indices);
            let merged = merge_catalog_and_backends(&catalog_res.document, &indices, pref);
            let engine = SearchEngine::new(merged);
            let _ = tx.send(AsyncIndexPayload {
                generation,
                engine,
                index_updates,
                statuses,
            });
        });

        let weak = Rc::downgrade(self);
        glib::timeout_add_local(Duration::from_millis(10), move || {
            let Some(ctrl) = weak.upgrade() else {
                return glib::ControlFlow::Break;
            };
            match rx.try_recv() {
                Ok(payload) => {
                    if payload.generation == ctrl.reload_generation.get() {
                        *ctrl.engine.borrow_mut() = payload.engine;
                        *ctrl.backend_statuses.borrow_mut() = payload.statuses;
                        // Preserve any explicitly checked Flatpak remote updates while replacing
                        // offline APT/Pacman index updates with fresh local database truth.
                        let mut merged_updates: Vec<PackageUpdate> = ctrl
                            .updates_cache
                            .borrow()
                            .iter()
                            .filter(|u| u.backend == BackendKind::Flatpak)
                            .cloned()
                            .collect();
                        merged_updates.extend(payload.index_updates);
                        *ctrl.updates_cache.borrow_mut() = merged_updates;
                        ctrl.refresh_all_views();
                    }
                    glib::ControlFlow::Break
                }
                Err(mpsc::TryRecvError::Empty) => glib::ControlFlow::Continue,
                Err(mpsc::TryRecvError::Disconnected) => glib::ControlFlow::Break,
            }
        });
    }

    fn spawn_async_remote_update_check(self: &Rc<Self>) {
        let backends = self.backends.clone();
        let (tx, rx) = mpsc::channel::<Vec<PackageUpdate>>();
        thread::spawn(move || {
            let mut updates = Vec::new();
            for b in &backends {
                if b.is_available() {
                    if let Ok(upds) = b.list_updates() {
                        updates.extend(upds);
                    }
                }
            }
            let _ = tx.send(updates);
        });

        let weak = Rc::downgrade(self);
        glib::timeout_add_local(Duration::from_millis(15), move || {
            let Some(ctrl) = weak.upgrade() else {
                return glib::ControlFlow::Break;
            };
            match rx.try_recv() {
                Ok(updates) => {
                    let count = updates.len();
                    *ctrl.updates_cache.borrow_mut() = updates;
                    ctrl.refresh_all_views();
                    ctrl.show_toast(&format!(
                        "Update check complete ({count} update(s) available)."
                    ));
                    glib::ControlFlow::Break
                }
                Err(mpsc::TryRecvError::Empty) => glib::ControlFlow::Continue,
                Err(mpsc::TryRecvError::Disconnected) => glib::ControlFlow::Break,
            }
        });
    }

    fn reload_backend_data(self: &Rc<Self>) {
        self.spawn_async_index_reload();
    }

    fn refresh_all_views(self: &Rc<Self>) {
        let open_cb = self.make_open_details_cb();
        let rem_cb = self.make_remove_cb();
        let updates_len = self.updates_cache.borrow().len();

        {
            let eng = self.engine.borrow();
            self.home_view.refresh(&eng, updates_len, open_cb.clone());
            let _ = self.search_view.refresh(&eng, open_cb.clone());
            let _ = self.categories_view.refresh(&eng, open_cb.clone());
            let _ = self.installed_view.refresh(&eng, open_cb, rem_cb);
            if let Some((cur_entry, _)) = self.details_view.current_selection() {
                if let Some(fresh) = eng.get_by_id(&cur_entry.id) {
                    self.details_view.display_entry(fresh);
                }
            }
        }

        let weak_upd = Rc::downgrade(self);
        let _ = self.updates_view.refresh(
            &self.updates_cache.borrow(),
            Rc::new(move |u: PackageUpdate| {
                if let Some(ctrl) = weak_upd.upgrade() {
                    ctrl.enqueue_update_one(
                        &u.display_name,
                        u.backend,
                        &u.package_id,
                        u.user_scope,
                    );
                }
            }),
        );

        self.settings_view
            .refresh_backends(&self.backend_statuses.borrow());
        self.refresh_queue_only();
    }

    fn enqueue_mutation(
        self: &Rc<Self>,
        title: String,
        backend: BackendKind,
        mutation: BackendMutation,
    ) -> Result<OperationId, AppHubError> {
        let res = self.op_manager.enqueue(title, backend, mutation);
        match &res {
            Ok(_) => {
                self.refresh_queue_only();
                self.start_event_pump_if_needed();
            }
            Err(e) => {
                self.show_toast(&e.to_string());
            }
        }
        res
    }

    fn start_event_pump_if_needed(self: &Rc<Self>) {
        if self.pump_active.get() {
            return;
        }
        self.pump_active.set(true);
        let ctrl = self.clone();
        let mut pulse_div: u8 = 0;
        glib::timeout_add_local(Duration::from_millis(40), move || {
            let mut saw_update = false;
            let mut saw_mutated = false;
            while let Ok(evt) = ctrl.op_rx.borrow().try_recv() {
                match evt {
                    OperationEvent::Updated(_) => saw_update = true,
                    OperationEvent::BackendMutated(_) => saw_mutated = true,
                }
            }
            if saw_mutated {
                ctrl.refresh_queue_only();
                ctrl.reload_backend_data();
            } else if saw_update {
                ctrl.refresh_queue_only();
            }

            let all_done = ctrl
                .op_manager
                .snapshots()
                .iter()
                .all(|s| s.status.is_terminal());
            if all_done {
                ctrl.pump_active.set(false);
                if ctrl.pending_remote_update_check.replace(false) {
                    ctrl.spawn_async_remote_update_check();
                }
                glib::ControlFlow::Break
            } else {
                pulse_div = pulse_div.wrapping_add(1);
                if pulse_div % 4 == 0 {
                    ctrl.queue_view.pulse_active_indeterminate();
                }
                glib::ControlFlow::Continue
            }
        });
    }

    fn prompt_and_install(self: &Rc<Self>, entry: UnifiedAppEntry, src: AppSourceOption) {
        let mut body = format!(
            "Install '{}' from {}?\n\n• Package ID: {}\n• Repository: {}\n• Version: {}",
            entry.name,
            src.backend.display_label(),
            src.package_id,
            src.repository,
            src.version
        );
        if src.origin_note == OriginNote::UbuntuSnapTransition {
            body.push_str(
                "\n\n⚠ Note: This Ubuntu APT package is a transitional wrapper that pulls snapd.",
            );
        }
        let ctrl = self.clone();
        show_confirm_modal(
            &self.window,
            &format!("Install {}", entry.name),
            &body,
            "Install",
            false,
            move || {
                let _ = ctrl.enqueue_mutation(
                    format!("Install {} ({})", entry.name, src.backend.display_label()),
                    src.backend,
                    BackendMutation::Install {
                        package_id: src.package_id.clone(),
                        remote: Some(src.repository.clone()),
                        user_scope: src.user_scope,
                    },
                );
                ctrl.navigate_to(AppPage::Queue);
            },
        );
    }

    fn prompt_and_remove(self: &Rc<Self>, entry: UnifiedAppEntry, src: AppSourceOption) {
        let mut rev_note = String::new();
        if let Some(bk) = self.backends.iter().find(|b| b.kind() == src.backend) {
            if let Ok(Some(det)) = bk.get_details(&src.package_id) {
                if !det.reverse_dependencies.is_empty() {
                    rev_note = format!(
                        "\n\n⚠ Installed packages depending on this: {}",
                        det.reverse_dependencies.join(", ")
                    );
                }
            }
        }
        let body = format!(
            "Remove '{}' ({}) via {}?{}\n\nPersonal user files in your home directory will not be deleted.",
            entry.name,
            src.package_id,
            src.backend.display_label(),
            rev_note
        );
        let ctrl = self.clone();
        show_confirm_modal(
            &self.window,
            &format!("Remove {}", entry.name),
            &body,
            "Remove",
            true,
            move || {
                let _ = ctrl.enqueue_mutation(
                    format!("Remove {} ({})", entry.name, src.backend.display_label()),
                    src.backend,
                    BackendMutation::Remove {
                        package_id: src.package_id.clone(),
                        user_scope: src.user_scope,
                    },
                );
                ctrl.navigate_to(AppPage::Queue);
            },
        );
    }

    fn enqueue_update_one(
        self: &Rc<Self>,
        display_name: &str,
        backend: BackendKind,
        package_id: &str,
        user_scope: bool,
    ) {
        if backend == BackendKind::Pacman {
            self.prompt_and_update_all();
            return;
        }
        let _ = self.enqueue_mutation(
            format!("Update {display_name} ({})", backend.display_label()),
            backend,
            BackendMutation::UpdateOne {
                package_id: package_id.to_string(),
                user_scope,
            },
        );
        self.navigate_to(AppPage::Queue);
    }

    fn execute_refresh_and_update_check(self: &Rc<Self>) {
        let mut enqueued_any = false;
        for b in &self.backends {
            if b.is_available()
                && b.kind() != BackendKind::Pacman
                && self
                    .enqueue_mutation(
                        format!("Refresh {} Metadata", b.kind().display_label()),
                        b.kind(),
                        BackendMutation::RefreshMetadata,
                    )
                    .is_ok()
            {
                enqueued_any = true;
            }
        }
        if enqueued_any {
            self.pending_remote_update_check.set(true);
            self.navigate_to(AppPage::Queue);
        } else {
            self.spawn_async_remote_update_check();
        }
    }

    fn enqueue_refresh_metadata(self: &Rc<Self>) {
        let has_privileged_apt = self
            .backends
            .iter()
            .any(|b| b.kind() == BackendKind::Apt && b.is_available());
        if has_privileged_apt {
            let ctrl = self.clone();
            show_confirm_modal(
                &self.window,
                "Check for Package Updates",
                "Refresh APT repository metadata (requires PolicyKit authorization) and query active package sources for updates?",
                "Check Updates",
                false,
                move || {
                    ctrl.execute_refresh_and_update_check();
                },
            );
        } else {
            self.execute_refresh_and_update_check();
        }
    }

    fn prompt_and_update_all(self: &Rc<Self>) {
        let count = self.updates_cache.borrow().len();
        let ctrl = self.clone();
        show_confirm_modal(
            &self.window,
            "Apply Available Updates",
            &format!(
                "Apply {count} available update(s) across your active package managers? (On Arch Linux, Pacman runs a full 'pacman -Syu' sync-upgrade to prevent partial upgrades.)"
            ),
            "Update All",
            false,
            move || {
                let planned =
                    plan_update_all_mutations(&ctrl.backends, &ctrl.updates_cache.borrow());
                for (title, kind, mutation) in planned {
                    let _ = ctrl.enqueue_mutation(title, kind, mutation);
                }
                ctrl.navigate_to(AppPage::Queue);
            },
        );
    }

    fn prompt_and_enable_banyux_apt_repo(self: &Rc<Self>) {
        let ctrl = self.clone();
        show_confirm_modal(
            &self.window,
            "Enable Official BANYUX APT Repository",
            "Add the signed Official BANYUX APT Repository (https://muktiaji13.github.io/banyux-apt-repo stable main) to /etc/apt/sources.list.d/banyux.list and refresh APT package metadata? (PolicyKit authentication required)",
            "Enable APT Repo",
            false,
            move || {
                let _ = ctrl.enqueue_mutation(
                    "Configure Official BANYUX APT Repository".to_string(),
                    BackendKind::Apt,
                    BackendMutation::ConfigureBanyuxAptRepo,
                );
                ctrl.navigate_to(AppPage::Queue);
            },
        );
    }

    fn prompt_and_enable_flathub(self: &Rc<Self>, user_scope: bool) {
        let scope_txt = if user_scope {
            "current user (~/.local/share/flatpak, no root password required)"
        } else {
            "system-wide (/var/lib/flatpak, PolicyKit authentication required)"
        };
        let ctrl = self.clone();
        show_confirm_modal(
            &self.window,
            "Add Flathub Repository",
            &format!(
                "Add the official Flathub repository (https://dl.flathub.org/repo/flathub.flatpakrepo) for {scope_txt}?"
            ),
            "Enable Flathub",
            false,
            move || {
                let _ = ctrl.enqueue_mutation(
                    "Configure Flathub Remote".to_string(),
                    BackendKind::Flatpak,
                    BackendMutation::ConfigureFlathub { user_scope },
                );
                ctrl.navigate_to(AppPage::Queue);
            },
        );
    }

    fn apply_and_save_settings(self: &Rc<Self>, cfg: AppSettings) {
        match self
            .settings_store
            .save(&cfg, self.had_corrupt_settings.get())
        {
            Ok(()) => {
                self.had_corrupt_settings.set(false);
                apply_theme_mode(&self.window, cfg.theme);
                self.search_view
                    .set_show_all_packages(cfg.show_all_packages);
                *self.settings.borrow_mut() = cfg;
                self.reload_backend_data();
                self.show_toast("Settings saved.");
            }
            Err(e) => self.show_toast(&format!("Could not save settings: {e}")),
        }
    }

    fn refresh_remote_catalog(self: &Rc<Self>, url: &str) {
        let trimmed = url.trim();
        if trimmed.is_empty() {
            self.show_toast("Enter an https:// catalog URL first.");
            return;
        }
        if let Err(e) = validate_https_url(trimmed) {
            self.show_toast(&format!("Invalid catalog URL: {e}"));
            return;
        }
        let target_url = trimmed.to_string();
        let cache_dir = self.cache_dir.clone();
        self.show_toast("Refreshing public catalog in background…");

        let (tx, rx) =
            mpsc::channel::<Result<crate::catalog::schema::CatalogDocument, AppHubError>>();
        thread::spawn(move || {
            let res = fetch_and_cache_public_catalog(&target_url, &cache_dir);
            let _ = tx.send(res);
        });

        let weak = Rc::downgrade(self);
        glib::timeout_add_local(Duration::from_millis(25), move || {
            let Some(ctrl) = weak.upgrade() else {
                return glib::ControlFlow::Break;
            };
            match rx.try_recv() {
                Ok(Ok(doc)) => {
                    ctrl.reload_backend_data();
                    ctrl.show_toast(&format!(
                        "Updated public catalog ({} apps, v{}).",
                        doc.apps.len(),
                        doc.catalog_version
                    ));
                    glib::ControlFlow::Break
                }
                Ok(Err(e)) => {
                    ctrl.show_toast(&format!(
                        "Catalog update failed ({e}); keeping local catalog."
                    ));
                    glib::ControlFlow::Break
                }
                Err(mpsc::TryRecvError::Empty) => glib::ControlFlow::Continue,
                Err(mpsc::TryRecvError::Disconnected) => glib::ControlFlow::Break,
            }
        });
    }

    fn clear_metadata_cache(self: &Rc<Self>) {
        let store = VersionedCacheStore::new(self.cache_dir.clone());
        match store.clear_all() {
            Ok(()) => {
                self.reload_backend_data();
                self.show_toast("Cleared metadata cache and reloaded package state.");
            }
            Err(e) => self.show_toast(&format!("Cache clear failed: {e}")),
        }
    }
}
