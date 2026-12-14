// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Mukutist

use crate::package::model::{BackendKind, PackageUpdate};
use crate::ui::home::clear_box;
use crate::ui::widgets::make_badge;
use gtk4::prelude::*;
use libadwaita as adw;
use std::cell::Cell;
use std::rc::Rc;

pub struct UpdatesView {
    pub root: gtk4::Box,
    summary_lbl: gtk4::Label,
    update_all_btn: gtk4::Button,
    list_box: gtk4::Box,
    visible_count: Rc<Cell<usize>>,
}

impl UpdatesView {
    pub fn new(on_refresh_meta: Rc<dyn Fn()>, on_update_all: Rc<dyn Fn()>) -> Self {
        let root = gtk4::Box::new(gtk4::Orientation::Vertical, 12);
        root.set_margin_top(18);
        root.set_margin_bottom(18);
        root.set_margin_start(22);
        root.set_margin_end(22);

        let top_bar = gtk4::Box::new(gtk4::Orientation::Horizontal, 10);
        let summary_lbl = gtk4::Label::new(Some("Available Package Updates"));
        summary_lbl.set_hexpand(true);
        summary_lbl.set_xalign(0.0);
        summary_lbl.set_ellipsize(gtk4::pango::EllipsizeMode::End);
        summary_lbl.add_css_class("banyux-section-title");
        top_bar.append(&summary_lbl);

        let refresh_btn = gtk4::Button::with_label("Check Updates");
        refresh_btn.connect_clicked(move |_| on_refresh_meta());
        top_bar.append(&refresh_btn);

        let update_all_btn = gtk4::Button::with_label("Update All");
        update_all_btn.add_css_class("banyux-primary-btn");
        update_all_btn.connect_clicked(move |_| on_update_all());
        top_bar.append(&update_all_btn);
        root.append(&top_bar);

        let list_box = gtk4::Box::new(gtk4::Orientation::Vertical, 10);
        let scroller = gtk4::ScrolledWindow::builder()
            .hscrollbar_policy(gtk4::PolicyType::Automatic)
            .propagate_natural_width(false)
            .vexpand(true)
            .child(&list_box)
            .build();
        root.append(&scroller);

        Self {
            root,
            summary_lbl,
            update_all_btn,
            list_box,
            visible_count: Rc::new(Cell::new(0)),
        }
    }

    pub fn visible_count(&self) -> usize {
        self.visible_count.get()
    }

    pub fn refresh(
        &self,
        updates: &[PackageUpdate],
        on_update_one: Rc<dyn Fn(PackageUpdate)>,
    ) -> usize {
        let count = updates.len();
        self.visible_count.set(count);
        self.summary_lbl
            .set_text(&format!("Available Updates ({count})"));
        self.update_all_btn.set_sensitive(count > 0);

        clear_box(&self.list_box);
        if updates.is_empty() {
            let up_to_date = adw::StatusPage::builder()
                .icon_name("emblem-ok-symbolic")
                .title("System & Applications Up to Date")
                .description("No pending updates reported by your active package managers.")
                .build();
            self.list_box.append(&up_to_date);
            return 0;
        }

        for upd in updates.iter().take(150) {
            let card = gtk4::Box::new(gtk4::Orientation::Horizontal, 12);
            card.add_css_class("banyux-card");

            let col = gtk4::Box::new(gtk4::Orientation::Vertical, 4);
            col.set_hexpand(true);

            let top = gtk4::Box::new(gtk4::Orientation::Horizontal, 8);
            let nl = gtk4::Label::new(Some(&upd.display_name));
            nl.set_xalign(0.0);
            nl.set_ellipsize(gtk4::pango::EllipsizeMode::End);
            nl.set_max_width_chars(34);
            nl.add_css_class("banyux-section-title");
            top.append(&nl);
            top.append(&make_badge(upd.backend.display_label(), "banyux-badge"));
            let repo_badge = make_badge(&upd.repository, "banyux-badge");
            repo_badge.set_ellipsize(gtk4::pango::EllipsizeMode::Middle);
            repo_badge.set_max_width_chars(24);
            repo_badge.set_tooltip_text(Some(&upd.repository));
            top.append(&repo_badge);
            col.append(&top);

            let ver_txt = format!(
                "{} :  {}  ->  {}",
                upd.package_id, upd.installed_version, upd.available_version
            );
            let vl = gtk4::Label::new(Some(&ver_txt));
            vl.set_xalign(0.0);
            vl.set_hexpand(true);
            vl.set_single_line_mode(true);
            vl.set_ellipsize(gtk4::pango::EllipsizeMode::End);
            vl.add_css_class("banyux-muted");
            col.append(&vl);
            card.append(&col);

            let btn_lbl = if upd.backend == BackendKind::Pacman {
                "Sync & Upgrade System"
            } else {
                "Update"
            };
            let btn = gtk4::Button::with_label(btn_lbl);
            btn.add_css_class("banyux-primary-btn");
            btn.set_valign(gtk4::Align::Center);
            let cb = on_update_one.clone();
            let u_clone = upd.clone();
            btn.connect_clicked(move |_| cb(u_clone.clone()));
            card.append(&btn);

            self.list_box.append(&card);
        }
        count
    }
}
