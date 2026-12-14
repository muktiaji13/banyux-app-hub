// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Mukutist

use crate::package::model::OriginNote;
use crate::search::merger::UnifiedAppEntry;
use gtk4::pango::EllipsizeMode;
use gtk4::prelude::*;
use std::path::Path;
use std::rc::Rc;

pub fn build_app_icon(
    icon_path: Option<&str>,
    icon_name: Option<&str>,
    pixel_size: i32,
) -> gtk4::Image {
    if let Some(p) = icon_path {
        let path = Path::new(p);
        if path.is_file() {
            let img = gtk4::Image::from_file(path);
            img.set_pixel_size(pixel_size);
            return img;
        }
    }
    let display = gtk4::gdk::Display::default();
    if let (Some(disp), Some(name)) = (display, icon_name) {
        let theme = gtk4::IconTheme::for_display(&disp);
        if theme.has_icon(name) {
            let img = gtk4::Image::from_icon_name(name);
            img.set_pixel_size(pixel_size);
            return img;
        }
    }
    let fallback = gtk4::Image::from_icon_name("application-x-executable-symbolic");
    fallback.set_pixel_size(pixel_size);
    fallback
}

pub fn make_badge(text: &str, css_class: &str) -> gtk4::Label {
    let lbl = gtk4::Label::new(Some(text));
    lbl.add_css_class(css_class);
    lbl
}

pub fn format_bytes_human(bytes: Option<u64>) -> String {
    let Some(b) = bytes else {
        return "Unknown".to_string();
    };
    if b >= 1_073_741_824 {
        format!("{:.2} GiB", (b as f64) / 1_073_741_824.0)
    } else if b >= 1_048_576 {
        format!("{:.1} MiB", (b as f64) / 1_048_576.0)
    } else if b >= 1024 {
        format!("{:.1} KiB", (b as f64) / 1024.0)
    } else {
        format!("{b} B")
    }
}

pub fn build_app_summary_card(
    entry: &UnifiedAppEntry,
    on_open_details: Rc<dyn Fn(String)>,
) -> gtk4::Box {
    let card = gtk4::Box::new(gtk4::Orientation::Horizontal, 12);
    card.add_css_class("banyux-card");
    card.set_hexpand(true);

    let icon = build_app_icon(entry.icon_path.as_deref(), entry.icon_name.as_deref(), 42);
    icon.set_valign(gtk4::Align::Center);
    card.append(&icon);

    let text_col = gtk4::Box::new(gtk4::Orientation::Vertical, 4);
    text_col.set_hexpand(true);

    let title_row = gtk4::Box::new(gtk4::Orientation::Horizontal, 6);
    let name_lbl = gtk4::Label::new(Some(&entry.name));
    name_lbl.set_xalign(0.0);
    name_lbl.set_ellipsize(EllipsizeMode::End);
    name_lbl.set_max_width_chars(36);
    name_lbl.add_css_class("banyux-section-title");
    title_row.append(&name_lbl);

    if entry.verified_metadata {
        let v = make_badge("✓ Verified", "banyux-badge-verified");
        v.set_tooltip_text(Some(
            "BANYUX verified this application's metadata and official package mapping.",
        ));
        title_row.append(&v);
    }
    if entry.is_installed() {
        title_row.append(&make_badge("Installed", "banyux-badge-verified"));
    }
    text_col.append(&title_row);

    let sum_lbl = gtk4::Label::new(Some(&entry.summary));
    sum_lbl.set_xalign(0.0);
    sum_lbl.set_ellipsize(EllipsizeMode::End);
    sum_lbl.set_max_width_chars(72);
    sum_lbl.add_css_class("banyux-muted");
    text_col.append(&sum_lbl);

    let src_row = gtk4::Box::new(gtk4::Orientation::Horizontal, 6);
    for src in &entry.sources {
        let label = if src.origin_note == OriginNote::UbuntuSnapTransition {
            format!("{} (Snap Wrapper)", src.backend.display_label())
        } else {
            src.backend.display_label().to_string()
        };
        let cls = if src.origin_note == OriginNote::UbuntuSnapTransition {
            "banyux-badge-warn"
        } else {
            "banyux-badge"
        };
        src_row.append(&make_badge(&label, cls));
    }
    text_col.append(&src_row);
    card.append(&text_col);

    let open_btn = gtk4::Button::with_label("View");
    open_btn.set_valign(gtk4::Align::Center);
    let app_id = entry.id.clone();
    open_btn.connect_clicked(move |_| {
        on_open_details(app_id.clone());
    });
    card.append(&open_btn);

    card
}

pub fn show_confirm_modal(
    parent: &impl IsA<gtk4::Window>,
    heading: &str,
    body: &str,
    confirm_label: &str,
    destructive: bool,
    on_confirm: impl Fn() + 'static,
) {
    let dlg = gtk4::Window::builder()
        .transient_for(parent)
        .modal(true)
        .title(heading)
        .default_width(440)
        .resizable(false)
        .build();

    let root = gtk4::Box::new(gtk4::Orientation::Vertical, 14);
    root.set_margin_top(18);
    root.set_margin_bottom(18);
    root.set_margin_start(18);
    root.set_margin_end(18);

    let title_lbl = gtk4::Label::new(Some(heading));
    title_lbl.set_xalign(0.0);
    title_lbl.add_css_class("banyux-section-title");
    root.append(&title_lbl);

    let body_lbl = gtk4::Label::new(Some(body));
    body_lbl.set_xalign(0.0);
    body_lbl.set_wrap(true);
    body_lbl.set_wrap_mode(gtk4::pango::WrapMode::WordChar);
    root.append(&body_lbl);

    let btn_row = gtk4::Box::new(gtk4::Orientation::Horizontal, 10);
    btn_row.set_halign(gtk4::Align::End);

    let cancel_btn = gtk4::Button::with_label("Cancel");
    let dlg_cancel = dlg.clone();
    cancel_btn.connect_clicked(move |_| {
        dlg_cancel.close();
    });

    let ok_btn = gtk4::Button::with_label(confirm_label);
    if destructive {
        ok_btn.add_css_class("banyux-danger-btn");
    } else {
        ok_btn.add_css_class("banyux-primary-btn");
    }
    let dlg_ok = dlg.clone();
    ok_btn.connect_clicked(move |_| {
        on_confirm();
        dlg_ok.close();
    });

    btn_row.append(&cancel_btn);
    btn_row.append(&ok_btn);
    root.append(&btn_row);

    dlg.set_child(Some(&root));
    dlg.present();
}
