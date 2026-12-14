// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Mukutist

use crate::catalog::schema::CatalogCategory;
use crate::search::engine::SearchEngine;
use crate::ui::home::clear_box;
use crate::ui::widgets::build_app_summary_card;
use gtk4::prelude::*;
use libadwaita as adw;
use std::cell::Cell;
use std::rc::Rc;

pub struct CategoriesView {
    pub root: gtk4::Box,
    active_category: Rc<Cell<CatalogCategory>>,
    header_label: gtk4::Label,
    chips_flow: gtk4::FlowBox,
    results_box: gtk4::Box,
}

impl CategoriesView {
    pub fn new(on_category_changed: Rc<dyn Fn(CatalogCategory)>) -> Self {
        let root = gtk4::Box::new(gtk4::Orientation::Vertical, 14);
        root.set_margin_top(18);
        root.set_margin_bottom(18);
        root.set_margin_start(22);
        root.set_margin_end(22);

        let chips_flow = gtk4::FlowBox::new();
        chips_flow.set_selection_mode(gtk4::SelectionMode::None);
        chips_flow.set_max_children_per_line(7);
        chips_flow.set_row_spacing(6);
        chips_flow.set_column_spacing(6);

        let active_category = Rc::new(Cell::new(CatalogCategory::Internet));
        for cat in CatalogCategory::ALL {
            let btn = gtk4::Button::with_label(cat.label());
            let act = active_category.clone();
            let cb = on_category_changed.clone();
            btn.connect_clicked(move |_| {
                act.set(cat);
                cb(cat);
            });
            chips_flow.insert(&btn, -1);
        }
        root.append(&chips_flow);

        let header_label = gtk4::Label::new(Some("Category: Internet"));
        header_label.set_xalign(0.0);
        header_label.set_ellipsize(gtk4::pango::EllipsizeMode::End);
        header_label.add_css_class("banyux-section-title");
        root.append(&header_label);

        let results_box = gtk4::Box::new(gtk4::Orientation::Vertical, 10);
        let scroller = gtk4::ScrolledWindow::builder()
            .hscrollbar_policy(gtk4::PolicyType::Automatic)
            .propagate_natural_width(false)
            .vexpand(true)
            .child(&results_box)
            .build();
        root.append(&scroller);

        Self {
            root,
            active_category,
            header_label,
            chips_flow,
            results_box,
        }
    }

    pub fn set_category(&self, cat: CatalogCategory) {
        self.active_category.set(cat);
        let _ = &self.chips_flow;
    }

    pub fn refresh(&self, engine: &SearchEngine, on_open_details: Rc<dyn Fn(String)>) -> usize {
        let cat = self.active_category.get();
        let apps = engine.by_category(cat);
        self.header_label
            .set_text(&format!("{} ({} applications)", cat.label(), apps.len()));

        clear_box(&self.results_box);
        if apps.is_empty() {
            let empty = adw::StatusPage::builder()
                .icon_name("folder-symbolic")
                .title(format!("No {} Applications Found", cat.label()))
                .description(
                    "No desktop applications in this category are currently indexed in your active repositories.",
                )
                .build();
            self.results_box.append(&empty);
            return 0;
        }

        for app in apps.iter().take(60) {
            self.results_box
                .append(&build_app_summary_card(app, on_open_details.clone()));
        }
        apps.len()
    }
}
