// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Mukutist

use crate::config::settings::{AppSettings, SourcePreference, ThemeMode};
use crate::package::model::{BackendKind, BackendStatus};
use crate::ui::home::clear_box;
use crate::ui::widgets::make_badge;
use gtk4::prelude::*;
use std::rc::Rc;

pub struct SettingsView {
    pub root: gtk4::ScrolledWindow,
    backends_box: gtk4::Box,
    banyux_apt_banner: gtk4::Box,
    flathub_banner: gtk4::Box,
    source_pref_drop: gtk4::DropDown,
    theme_drop: gtk4::DropDown,
    show_all_switch: gtk4::Switch,
    catalog_url_entry: gtk4::Entry,
}

impl SettingsView {
    pub fn new(
        initial: &AppSettings,
        on_save_settings: Rc<dyn Fn(AppSettings)>,
        on_enable_banyux_apt_repo: Rc<dyn Fn()>,
        on_enable_flathub: Rc<dyn Fn(bool)>,
        on_refresh_remote_catalog: Rc<dyn Fn(String)>,
        on_clear_cache: Rc<dyn Fn()>,
    ) -> Self {
        let col = gtk4::Box::new(gtk4::Orientation::Vertical, 16);
        col.set_margin_top(18);
        col.set_margin_bottom(24);
        col.set_margin_start(22);
        col.set_margin_end(22);

        let hdr = gtk4::Label::new(Some("Settings & Package Sources"));
        hdr.set_xalign(0.0);
        hdr.add_css_class("banyux-section-title");
        col.append(&hdr);

        // Active Package Backends
        let bk_card = gtk4::Box::new(gtk4::Orientation::Vertical, 10);
        bk_card.add_css_class("banyux-card");
        let bk_title = gtk4::Label::new(Some("Detected Package Manager Backends"));
        bk_title.set_xalign(0.0);
        bk_title.add_css_class("banyux-section-title");
        let backends_box = gtk4::Box::new(gtk4::Orientation::Vertical, 8);
        bk_card.append(&bk_title);
        bk_card.append(&backends_box);

        // Explicit Opt-In Official BANYUX APT Repository Setup Banner (Debian/Ubuntu/BANYUX OS)
        let banyux_apt_banner = gtk4::Box::new(gtk4::Orientation::Vertical, 8);
        banyux_apt_banner.add_css_class("banyux-update-banner");
        banyux_apt_banner.set_visible(false);
        let apt_desc = gtk4::Label::new(Some(
            "Official BANYUX APT Repository (https://muktiaji13.github.io/banyux-apt-repo) is not configured in /etc/apt/sources.list.d yet. Enable it to install and receive signed APT updates for all BANYUX applications.",
        ));
        apt_desc.set_xalign(0.0);
        apt_desc.set_wrap(true);
        apt_desc.set_wrap_mode(gtk4::pango::WrapMode::WordChar);
        banyux_apt_banner.append(&apt_desc);

        let apt_btns = gtk4::Box::new(gtk4::Orientation::Horizontal, 10);
        let apt_enable_btn = gtk4::Button::with_label("Enable BANYUX APT Repo (Polkit)");
        apt_enable_btn.add_css_class("banyux-primary-btn");
        apt_enable_btn.connect_clicked(move |_| on_enable_banyux_apt_repo());
        apt_btns.append(&apt_enable_btn);
        let apt_btns_scroll = gtk4::ScrolledWindow::builder()
            .hscrollbar_policy(gtk4::PolicyType::Automatic)
            .vscrollbar_policy(gtk4::PolicyType::Never)
            .propagate_natural_width(false)
            .child(&apt_btns)
            .build();
        banyux_apt_banner.append(&apt_btns_scroll);
        bk_card.append(&banyux_apt_banner);

        // Explicit Opt-In Flathub Remote Setup Banner
        let flathub_banner = gtk4::Box::new(gtk4::Orientation::Vertical, 8);
        flathub_banner.add_css_class("banyux-update-banner");
        flathub_banner.set_visible(false);
        let fh_desc = gtk4::Label::new(Some(
            "Flathub (https://flathub.org) is not configured yet. BANYUX App Hub never adds third-party remotes without your explicit consent.",
        ));
        fh_desc.set_xalign(0.0);
        fh_desc.set_wrap(true);
        fh_desc.set_wrap_mode(gtk4::pango::WrapMode::WordChar);
        flathub_banner.append(&fh_desc);

        let fh_btns = gtk4::Box::new(gtk4::Orientation::Horizontal, 10);
        let fh_user_btn = gtk4::Button::with_label("Enable Flathub (User, No Root)");
        fh_user_btn.add_css_class("banyux-primary-btn");
        let cb_u = on_enable_flathub.clone();
        fh_user_btn.connect_clicked(move |_| cb_u(true));

        let fh_sys_btn = gtk4::Button::with_label("Enable Flathub (System, Polkit)");
        let cb_s = on_enable_flathub;
        fh_sys_btn.connect_clicked(move |_| cb_s(false));
        fh_btns.append(&fh_user_btn);
        fh_btns.append(&fh_sys_btn);
        let fh_btns_scroll = gtk4::ScrolledWindow::builder()
            .hscrollbar_policy(gtk4::PolicyType::Automatic)
            .vscrollbar_policy(gtk4::PolicyType::Never)
            .propagate_natural_width(false)
            .child(&fh_btns)
            .build();
        flathub_banner.append(&fh_btns_scroll);
        bk_card.append(&flathub_banner);
        col.append(&bk_card);

        // Preferences Card
        let pref_card = gtk4::Box::new(gtk4::Orientation::Vertical, 12);
        pref_card.add_css_class("banyux-card");
        let pref_title = gtk4::Label::new(Some("Store Preferences"));
        pref_title.set_xalign(0.0);
        pref_title.add_css_class("banyux-section-title");
        pref_card.append(&pref_title);

        let src_row = gtk4::Box::new(gtk4::Orientation::Horizontal, 12);
        let src_lbl = gtk4::Label::new(Some("Default Source Priority:"));
        src_lbl.set_hexpand(true);
        src_lbl.set_xalign(0.0);
        src_lbl.set_wrap(true);
        src_lbl.set_wrap_mode(gtk4::pango::WrapMode::WordChar);
        let source_pref_drop = gtk4::DropDown::new(
            Some(gtk4::StringList::new(&[
                "Official Repo First",
                "Trusted Flatpak First",
            ])),
            gtk4::Expression::NONE,
        );
        source_pref_drop.set_selected(match initial.source_preference {
            SourcePreference::OfficialNativeFirst => 0,
            SourcePreference::FlatpakFirst => 1,
        });
        src_row.append(&src_lbl);
        src_row.append(&source_pref_drop);
        pref_card.append(&src_row);

        let theme_row = gtk4::Box::new(gtk4::Orientation::Horizontal, 12);
        let theme_lbl = gtk4::Label::new(Some("Appearance Theme:"));
        theme_lbl.set_hexpand(true);
        theme_lbl.set_xalign(0.0);
        theme_lbl.set_wrap(true);
        theme_lbl.set_wrap_mode(gtk4::pango::WrapMode::WordChar);
        let theme_drop = gtk4::DropDown::new(
            Some(gtk4::StringList::new(&[
                "System Default",
                "Dark (BANYUX Stitch Slate)",
                "Light",
            ])),
            gtk4::Expression::NONE,
        );
        theme_drop.set_selected(match initial.theme {
            ThemeMode::System => 0,
            ThemeMode::Dark => 1,
            ThemeMode::Light => 2,
        });
        theme_row.append(&theme_lbl);
        theme_row.append(&theme_drop);
        pref_card.append(&theme_row);

        let all_row = gtk4::Box::new(gtk4::Orientation::Horizontal, 12);
        let all_lbl = gtk4::Label::new(Some("Show CLI, Libraries & System Packages in Search:"));
        all_lbl.set_hexpand(true);
        all_lbl.set_xalign(0.0);
        all_lbl.set_wrap(true);
        all_lbl.set_wrap_mode(gtk4::pango::WrapMode::WordChar);
        let show_all_switch = gtk4::Switch::new();
        show_all_switch.set_active(initial.show_all_packages);
        all_row.append(&all_lbl);
        all_row.append(&show_all_switch);
        pref_card.append(&all_row);

        let url_lbl = gtk4::Label::new(Some(
            "Optional Public Static Catalog HTTPS URL (leave blank for offline bundled catalog):",
        ));
        url_lbl.set_xalign(0.0);
        url_lbl.set_wrap(true);
        url_lbl.set_wrap_mode(gtk4::pango::WrapMode::WordChar);
        url_lbl.add_css_class("banyux-muted");
        pref_card.append(&url_lbl);

        let url_row = gtk4::Box::new(gtk4::Orientation::Horizontal, 10);
        let catalog_url_entry = gtk4::Entry::new();
        catalog_url_entry.set_hexpand(true);
        catalog_url_entry.set_width_chars(12);
        catalog_url_entry.set_placeholder_text(Some(
            "https://raw.githubusercontent.com/<org>/<repo>/main/catalog/apps.json",
        ));
        catalog_url_entry.set_text(&initial.custom_catalog_url);
        let fetch_cat_btn = gtk4::Button::with_label("Fetch Catalog");
        let url_entry_for_fetch = catalog_url_entry.clone();
        fetch_cat_btn.connect_clicked(move |_| {
            on_refresh_remote_catalog(url_entry_for_fetch.text().to_string());
        });
        url_row.append(&catalog_url_entry);
        url_row.append(&fetch_cat_btn);
        pref_card.append(&url_row);

        let action_row = gtk4::Box::new(gtk4::Orientation::Horizontal, 10);
        let clear_btn = gtk4::Button::with_label("Clear Metadata Cache");
        clear_btn.connect_clicked(move |_| on_clear_cache());

        let save_btn = gtk4::Button::with_label("Save & Apply Settings");
        save_btn.add_css_class("banyux-primary-btn");
        {
            let sp = source_pref_drop.clone();
            let td = theme_drop.clone();
            let sw = show_all_switch.clone();
            let ue = catalog_url_entry.clone();
            save_btn.connect_clicked(move |_| {
                let cfg = AppSettings {
                    schema_version: 1,
                    source_preference: if sp.selected() == 1 {
                        SourcePreference::FlatpakFirst
                    } else {
                        SourcePreference::OfficialNativeFirst
                    },
                    theme: match td.selected() {
                        0 => ThemeMode::System,
                        2 => ThemeMode::Light,
                        _ => ThemeMode::Dark,
                    },
                    show_all_packages: sw.is_active(),
                    custom_catalog_url: ue.text().trim().to_string(),
                };
                on_save_settings(cfg);
            });
        }
        action_row.append(&clear_btn);
        action_row.append(&save_btn);
        let action_scroll = gtk4::ScrolledWindow::builder()
            .hscrollbar_policy(gtk4::PolicyType::Automatic)
            .vscrollbar_policy(gtk4::PolicyType::Never)
            .propagate_natural_width(false)
            .child(&action_row)
            .build();
        pref_card.append(&action_scroll);
        col.append(&pref_card);

        let root = gtk4::ScrolledWindow::builder()
            .hscrollbar_policy(gtk4::PolicyType::Automatic)
            .propagate_natural_width(false)
            .vexpand(true)
            .child(&col)
            .build();

        let _ = (
            &source_pref_drop,
            &theme_drop,
            &show_all_switch,
            &catalog_url_entry,
        );
        Self {
            root,
            backends_box,
            banyux_apt_banner,
            flathub_banner,
            source_pref_drop,
            theme_drop,
            show_all_switch,
            catalog_url_entry,
        }
    }

    pub fn refresh_backends(&self, statuses: &[BackendStatus]) {
        let _ = (
            &self.source_pref_drop,
            &self.theme_drop,
            &self.show_all_switch,
            &self.catalog_url_entry,
        );
        clear_box(&self.backends_box);
        let mut banyux_apt_missing = false;
        let mut flathub_missing = false;

        for st in statuses {
            let row = gtk4::Box::new(gtk4::Orientation::Horizontal, 10);
            let name_lbl = gtk4::Label::new(Some(st.backend.display_label()));
            name_lbl.set_width_chars(12);
            name_lbl.set_ellipsize(gtk4::pango::EllipsizeMode::End);
            name_lbl.set_xalign(0.0);
            row.append(&name_lbl);

            if st.available {
                row.append(&make_badge("Active", "banyux-badge-verified"));
                let (srcs, full_tooltip) = if st.configured_sources.is_empty() {
                    ("No repositories/remotes configured".to_string(), None)
                } else if st.configured_sources.len() > 4 {
                    let preview = st.configured_sources[..4].join(", ");
                    let extra = st.configured_sources.len() - 4;
                    (
                        format!("Sources: {preview} (+{extra} more)"),
                        Some(format!(
                            "Configured sources:\n{}",
                            st.configured_sources.join("\n")
                        )),
                    )
                } else {
                    (
                        format!("Sources: {}", st.configured_sources.join(", ")),
                        None,
                    )
                };
                let sl = gtk4::Label::new(Some(&srcs));
                sl.set_xalign(0.0);
                sl.set_hexpand(true);
                sl.set_wrap(true);
                sl.set_wrap_mode(gtk4::pango::WrapMode::WordChar);
                sl.set_max_width_chars(52);
                if let Some(tip) = full_tooltip {
                    sl.set_tooltip_text(Some(&tip));
                }
                sl.add_css_class("banyux-muted");
                row.append(&sl);

                if st.backend == BackendKind::Apt
                    && !st.configured_sources.iter().any(|s| s == "banyux-apt-repo")
                {
                    banyux_apt_missing = true;
                }
                if st.backend == BackendKind::Flatpak
                    && !st.configured_sources.iter().any(|s| s == "flathub")
                {
                    flathub_missing = true;
                }
            } else {
                row.append(&make_badge("Inactive on this OS", "banyux-badge"));
            }
            self.backends_box.append(&row);
        }

        self.banyux_apt_banner.set_visible(banyux_apt_missing);
        self.flathub_banner.set_visible(flathub_missing);
    }
}
