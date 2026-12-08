// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Mukutist

use crate::package::operation::{OperationId, OperationSnapshot, OperationStatus, ProgressMode};
use crate::ui::home::clear_box;
use crate::ui::widgets::make_badge;
use gtk4::prelude::*;
use libadwaita as adw;
use std::cell::Cell;
use std::rc::Rc;

pub struct QueueView {
    pub root: gtk4::Box,
    header_lbl: gtk4::Label,
    list_box: gtk4::Box,
    item_count: Rc<Cell<usize>>,
}

impl QueueView {
    pub fn new() -> Self {
        let root = gtk4::Box::new(gtk4::Orientation::Vertical, 12);
        root.set_margin_top(18);
        root.set_margin_bottom(18);
        root.set_margin_start(22);
        root.set_margin_end(22);

        let header_lbl = gtk4::Label::new(Some("Operation Queue"));
        header_lbl.set_xalign(0.0);
        header_lbl.add_css_class("banyux-section-title");
        root.append(&header_lbl);

        let list_box = gtk4::Box::new(gtk4::Orientation::Vertical, 10);
        let scroller = gtk4::ScrolledWindow::builder()
            .hscrollbar_policy(gtk4::PolicyType::Never)
            .vexpand(true)
            .child(&list_box)
            .build();
        root.append(&scroller);

        Self {
            root,
            header_lbl,
            list_box,
            item_count: Rc::new(Cell::new(0)),
        }
    }

    pub fn item_count(&self) -> usize {
        self.item_count.get()
    }

    pub fn refresh(&self, snapshots: &[OperationSnapshot], on_cancel: Rc<dyn Fn(OperationId)>) {
        self.item_count.set(snapshots.len());
        let active = snapshots.iter().filter(|s| !s.status.is_terminal()).count();
        self.header_lbl.set_text(&format!(
            "Operation Queue ({} active, {} total)",
            active,
            snapshots.len()
        ));

        clear_box(&self.list_box);
        if snapshots.is_empty() {
            let empty = adw::StatusPage::builder()
                .icon_name("view-list-symbolic")
                .title("Operation Queue Empty")
                .description("Package installations, updates, and removals run serially here.")
                .build();
            self.list_box.append(&empty);
            return;
        }

        for snap in snapshots.iter().rev() {
            let card = gtk4::Box::new(gtk4::Orientation::Vertical, 8);
            card.add_css_class("banyux-card");

            let top = gtk4::Box::new(gtk4::Orientation::Horizontal, 8);
            let tl = gtk4::Label::new(Some(&snap.title));
            tl.set_hexpand(true);
            tl.set_xalign(0.0);
            tl.add_css_class("banyux-section-title");
            top.append(&tl);
            top.append(&make_badge(snap.backend.display_label(), "banyux-badge"));

            let status_cls = match snap.status {
                OperationStatus::Completed => "banyux-badge-verified",
                OperationStatus::Failed => "banyux-badge-warn",
                _ => "banyux-badge",
            };
            top.append(&make_badge(snap.status.label(), status_cls));

            if !snap.status.is_terminal() {
                let cancel_btn = gtk4::Button::with_label("Cancel");
                cancel_btn.set_sensitive(snap.can_cancel);
                if !snap.can_cancel {
                    cancel_btn.set_tooltip_text(Some(
                        "Cannot safely interrupt active package database commit.",
                    ));
                }
                let id = snap.id;
                let cb = on_cancel.clone();
                cancel_btn.connect_clicked(move |_| cb(id));
                top.append(&cancel_btn);
            }
            card.append(&top);

            let bar = gtk4::ProgressBar::new();
            match snap.progress {
                ProgressMode::Determinate(pct) => {
                    bar.set_fraction((f64::from(pct) / 100.0).clamp(0.0, 1.0));
                    bar.set_show_text(true);
                    bar.set_text(Some(&format!("{pct:.0}%")));
                }
                ProgressMode::Indeterminate => {
                    if snap.status.is_terminal() {
                        bar.set_fraction(0.0);
                    } else {
                        bar.set_pulse_step(0.2);
                        bar.pulse();
                    }
                }
            }
            card.append(&bar);

            let msg = gtk4::Label::new(Some(&snap.message));
            msg.set_xalign(0.0);
            msg.set_wrap(true);
            msg.add_css_class("banyux-muted");
            card.append(&msg);

            if let Some(err_txt) = &snap.error {
                let el = gtk4::Label::new(Some(&format!("Error: {err_txt}")));
                el.set_xalign(0.0);
                el.set_wrap(true);
                el.set_selectable(true);
                el.add_css_class("banyux-badge-warn");
                card.append(&el);
            }

            if !snap.log_lines.is_empty() {
                let exp = gtk4::Expander::new(Some("Transaction Output Log"));
                let log_lbl = gtk4::Label::new(Some(&snap.log_lines.join("\n")));
                log_lbl.set_xalign(0.0);
                log_lbl.set_wrap(true);
                log_lbl.set_selectable(true);
                exp.set_child(Some(&log_lbl));
                card.append(&exp);
            }

            self.list_box.append(&card);
        }
    }
}

impl Default for QueueView {
    fn default() -> Self {
        Self::new()
    }
}
