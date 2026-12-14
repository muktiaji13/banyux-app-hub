// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Mukutist

use crate::catalog::schema::CatalogCategory;
use crate::search::engine::SearchEngine;
use crate::ui::widgets::build_app_summary_card;
use gtk4::prelude::*;
use std::rc::Rc;

pub struct HomeView {
    pub root: gtk4::ScrolledWindow,
    updates_banner: gtk4::Box,
    updates_label: gtk4::Label,
    featured_box: gtk4::Box,
    recommended_box: gtk4::Box,
    recent_box: gtk4::Box,
}

impl HomeView {
    pub fn new(
        on_quick_search: Rc<dyn Fn(String)>,
        on_pick_category: Rc<dyn Fn(CatalogCategory)>,
        on_open_updates: Rc<dyn Fn()>,
    ) -> Self {
        let content = gtk4::Box::new(gtk4::Orientation::Vertical, 18);
        content.set_margin_top(20);
        content.set_margin_bottom(24);
        content.set_margin_start(22);
        content.set_margin_end(22);

        // Quick Search Header
        let search_entry = gtk4::SearchEntry::new();
        search_entry.set_placeholder_text(Some("Search applications, packages, or categories…"));
        let qs_cb = on_quick_search.clone();
        search_entry.connect_activate(move |entry| {
            qs_cb(entry.text().to_string());
        });
        content.append(&search_entry);

        // Updates Banner
        let updates_banner = gtk4::Box::new(gtk4::Orientation::Horizontal, 12);
        updates_banner.add_css_class("banyux-update-banner");
        updates_banner.set_visible(false);
        let updates_label = gtk4::Label::new(Some("Updates available"));
        updates_label.set_hexpand(true);
        updates_label.set_xalign(0.0);
        updates_label.set_ellipsize(gtk4::pango::EllipsizeMode::End);
        let view_upd_btn = gtk4::Button::with_label("View Updates");
        view_upd_btn.connect_clicked(move |_| {
            on_open_updates();
        });
        updates_banner.append(&updates_label);
        updates_banner.append(&view_upd_btn);
        content.append(&updates_banner);

        // Categories quick chips
        let cat_hdr = gtk4::Label::new(Some("Browse Categories"));
        cat_hdr.set_xalign(0.0);
        cat_hdr.add_css_class("banyux-section-title");
        content.append(&cat_hdr);

        let cat_flow = gtk4::FlowBox::new();
        cat_flow.set_selection_mode(gtk4::SelectionMode::None);
        cat_flow.set_max_children_per_line(7);
        cat_flow.set_row_spacing(8);
        cat_flow.set_column_spacing(8);
        for cat in CatalogCategory::ALL {
            let btn = gtk4::Button::with_label(cat.label());
            let cb = on_pick_category.clone();
            btn.connect_clicked(move |_| {
                cb(cat);
            });
            cat_flow.insert(&btn, -1);
        }
        content.append(&cat_flow);

        // Featured Apps
        let feat_hdr = gtk4::Label::new(Some("Featured Applications"));
        feat_hdr.set_xalign(0.0);
        feat_hdr.add_css_class("banyux-section-title");
        content.append(&feat_hdr);
        let featured_box = gtk4::Box::new(gtk4::Orientation::Vertical, 10);
        content.append(&featured_box);

        // Recommended Apps
        let rec_hdr = gtk4::Label::new(Some("Recommended for BANYUX OS"));
        rec_hdr.set_xalign(0.0);
        rec_hdr.add_css_class("banyux-section-title");
        content.append(&rec_hdr);
        let recommended_box = gtk4::Box::new(gtk4::Orientation::Vertical, 10);
        content.append(&recommended_box);

        // Installed / Ready Apps
        let recent_hdr = gtk4::Label::new(Some("Installed Desktop Applications"));
        recent_hdr.set_xalign(0.0);
        recent_hdr.add_css_class("banyux-section-title");
        content.append(&recent_hdr);
        let recent_box = gtk4::Box::new(gtk4::Orientation::Vertical, 10);
        content.append(&recent_box);

        let root = gtk4::ScrolledWindow::builder()
            .hscrollbar_policy(gtk4::PolicyType::Automatic)
            .propagate_natural_width(false)
            .vexpand(true)
            .child(&content)
            .build();

        Self {
            root,
            updates_banner,
            updates_label,
            featured_box,
            recommended_box,
            recent_box,
        }
    }

    pub fn refresh(
        &self,
        engine: &SearchEngine,
        updates_count: usize,
        on_open_details: Rc<dyn Fn(String)>,
    ) {
        if updates_count > 0 {
            self.updates_label.set_text(&format!(
                "{updates_count} package update(s) available from your repositories."
            ));
            self.updates_banner.set_visible(true);
        } else {
            self.updates_banner.set_visible(false);
        }

        clear_box(&self.featured_box);
        for app in engine.featured().into_iter().take(6) {
            self.featured_box
                .append(&build_app_summary_card(app, on_open_details.clone()));
        }

        clear_box(&self.recommended_box);
        for app in engine
            .recommended()
            .into_iter()
            .filter(|a| !a.featured)
            .take(6)
        {
            self.recommended_box
                .append(&build_app_summary_card(app, on_open_details.clone()));
        }

        clear_box(&self.recent_box);
        let installed: Vec<_> = engine
            .entries()
            .iter()
            .filter(|e| e.is_installed())
            .take(5)
            .collect();
        if installed.is_empty() {
            let empty =
                gtk4::Label::new(Some("No desktop applications detected as installed yet."));
            empty.set_xalign(0.0);
            empty.add_css_class("banyux-muted");
            self.recent_box.append(&empty);
        } else {
            for app in installed {
                self.recent_box
                    .append(&build_app_summary_card(app, on_open_details.clone()));
            }
        }
    }
}

pub fn clear_box(container: &gtk4::Box) {
    while let Some(child) = container.first_child() {
        container.remove(&child);
    }
}
