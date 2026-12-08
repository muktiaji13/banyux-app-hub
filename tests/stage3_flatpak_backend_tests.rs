// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Mukutist

use banyux_app_hub::error::AppHubError;
use banyux_app_hub::package::backend::{CommandOutput, CommandRunner, PackageBackend};
use banyux_app_hub::package::flatpak::{
    parse_appstream_xml_gzip, parse_flatpak_progress_line, FlatpakBackend,
};
use banyux_app_hub::package::model::{BackendMutation, CancelToken, PackageKind};
use flate2::write::GzEncoder;
use flate2::Compression;
use std::ffi::OsString;
use std::fs;
use std::io::{BufReader, Cursor, Write};
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Instant;

struct FlatpakMockRunner {
    calls: Mutex<Vec<Vec<String>>>,
    remotes_configured: Mutex<bool>,
}

impl FlatpakMockRunner {
    fn new(initially_configured: bool) -> Self {
        Self {
            calls: Mutex::new(Vec::new()),
            remotes_configured: Mutex::new(initially_configured),
        }
    }

    fn calls(&self) -> Vec<Vec<String>> {
        self.calls.lock().unwrap().clone()
    }
}

impl CommandRunner for FlatpakMockRunner {
    fn run_streaming(
        &self,
        program: &str,
        args: &[OsString],
        _cancel: &CancelToken,
        on_line: &mut dyn FnMut(&str),
    ) -> Result<CommandOutput, AppHubError> {
        let mut rec = vec![program.to_string()];
        rec.extend(args.iter().map(|a| a.to_string_lossy().into_owned()));
        self.calls.lock().unwrap().push(rec.clone());

        let has_remote_add = rec.iter().any(|s| s == "remote-add");
        if has_remote_add {
            *self.remotes_configured.lock().unwrap() = true;
            return Ok(CommandOutput {
                exit_code: Some(0),
                stdout: String::new(),
                stderr: String::new(),
            });
        }

        if rec.iter().any(|s| s == "remotes") {
            let configured = *self.remotes_configured.lock().unwrap();
            let out = if configured {
                "flathub\tFlathub\thttps://dl.flathub.org/repo/\tuser\n".to_string()
            } else {
                String::new()
            };
            for l in out.lines() {
                on_line(l);
            }
            return Ok(CommandOutput {
                exit_code: Some(0),
                stdout: out,
                stderr: String::new(),
            });
        }

        Ok(CommandOutput {
            exit_code: Some(0),
            stdout: String::new(),
            stderr: String::new(),
        })
    }
}

#[test]
fn streaming_appstream_xml_gzip_extracts_desktop_apps_skips_localized_duplicates_and_resolves_local_icons(
) {
    let tmp = std::env::temp_dir().join(format!("banyux_ah_fp_xml_{}", std::process::id()));
    let _ = fs::remove_dir_all(&tmp);
    let icons_root = tmp.join("icons");
    fs::create_dir_all(icons_root.join("128x128")).unwrap();
    let blender_icon = icons_root.join("128x128/org.blender.Blender.png");
    fs::write(&blender_icon, b"\x89PNG\r\n\x1a\n").unwrap();

    let mut localized_blocks = String::new();
    for lang in [
        "de", "es", "fr", "id", "it", "ja", "ko", "nl", "pl", "pt", "ru", "zh_CN",
    ] {
        localized_blocks.push_str(&format!(
            "<name xml:lang=\"{lang}\">Blender ({lang})</name>\n\
             <summary xml:lang=\"{lang}\">Localized summary {lang}</summary>\n\
             <description xml:lang=\"{lang}\"><p>Localized long text {lang}</p></description>\n"
        ));
    }

    let xml = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<components version="0.8" origin="flatpak">
  <component type="desktop-application">
    <id>org.blender.Blender.desktop</id>
    <name>Blender</name>
    <summary>Free and open source 3D creation suite</summary>
    {localized_blocks}
    <project_license>GPL-3.0-or-later</project_license>
    <developer><name>Blender Foundation</name></developer>
    <description>
      <p>Blender is the free and open source 3D creation suite.</p>
      <p>It supports modeling, rigging, animation, rendering, and compositing.</p>
    </description>
    <url type="homepage">https://www.blender.org/</url>
    <categories>
      <category>Graphics</category>
      <category>3DGraphics</category>
    </categories>
    <screenshots>
      <screenshot type="default">
        <image type="source">https://dl.flathub.org/media/org/blender/Blender/shot1.png</image>
      </screenshot>
    </screenshots>
    <releases>
      <release version="5.3.0" timestamp="1790000000"/>
      <release version="5.2.0" timestamp="1780000000"/>
    </releases>
  </component>
  <component type="runtime">
    <id>org.gnome.Platform</id>
    <name>GNOME Application Platform</name>
    <summary>Shared libraries used by GNOME applications</summary>
    <releases><release version="47"/></releases>
  </component>
</components>
"#
    );

    let mut gz = GzEncoder::new(Vec::new(), Compression::default());
    gz.write_all(xml.as_bytes()).unwrap();
    let compressed = gz.finish().unwrap();

    let records = parse_appstream_xml_gzip(
        BufReader::new(Cursor::new(compressed)),
        "flathub",
        Some(&icons_root),
    )
    .expect("stream parse appstream.xml.gz");

    assert_eq!(records.len(), 2);
    let blender = records
        .iter()
        .find(|r| r.package_id == "org.blender.Blender")
        .expect("normalized desktop suffix removed");
    assert_eq!(blender.display_name, "Blender");
    assert_eq!(blender.summary, "Free and open source 3D creation suite");
    assert!(blender.description.contains("3D creation suite"));
    assert!(!blender.description.contains("Localized long text"));
    assert_eq!(blender.version, "5.3.0");
    assert_eq!(blender.kind, PackageKind::DesktopApp);
    assert_eq!(
        blender.icon_path.as_deref(),
        Some(blender_icon.to_str().unwrap())
    );
    assert_eq!(blender.screenshots.len(), 1);

    let runtime = records
        .iter()
        .find(|r| r.package_id == "org.gnome.Platform")
        .unwrap();
    assert_eq!(runtime.kind, PackageKind::Runtime);

    assert_eq!(
        parse_flatpak_progress_line("Installing 3/5… 64%"),
        Some(64.0)
    );
    assert_eq!(parse_flatpak_progress_line("Updating metadata…"), None);

    let _ = fs::remove_dir_all(&tmp);
}

#[test]
fn missing_flathub_remote_is_never_added_silently_and_requires_explicit_configure_mutation() {
    let tmp = std::env::temp_dir().join(format!("banyux_ah_fp_consent_{}", std::process::id()));
    let _ = fs::remove_dir_all(&tmp);
    let sysroot = tmp.join("root");
    fs::create_dir_all(sysroot.join("usr/bin")).unwrap();
    fs::write(sysroot.join("usr/bin/flatpak"), "").unwrap();

    let runner = Arc::new(FlatpakMockRunner::new(false));
    let backend = FlatpakBackend::with_paths(
        sysroot,
        Some(tmp.join("user_fp")),
        tmp.join("cache"),
        runner.clone(),
    );
    assert!(backend.is_available());

    let idx = backend.load_index().expect("empty remote index succeeds");
    assert!(idx.configured_sources.is_empty());

    // Attempting install when Flathub is not configured MUST fail with RequiresFlathubRemote and NEVER run remote-add
    let cancel = CancelToken::new();
    let res = backend.execute_mutation(
        BackendMutation::Install {
            package_id: "org.videolan.VLC".to_string(),
            remote: Some("flathub".to_string()),
            user_scope: true,
        },
        &cancel,
        &mut |_| {},
    );
    assert_eq!(res, Err(AppHubError::RequiresFlathubRemote));
    assert!(
        !runner
            .calls()
            .iter()
            .any(|c| c.iter().any(|a| a == "remote-add")),
        "FlatpakBackend must NEVER silently execute flatpak remote-add"
    );

    // Explicit user-approved ConfigureFlathub mutation runs remote-add
    backend
        .execute_mutation(
            BackendMutation::ConfigureFlathub { user_scope: true },
            &cancel,
            &mut |_| {},
        )
        .expect("explicit ConfigureFlathub succeeds");
    assert!(runner
        .calls()
        .iter()
        .any(|c| c.iter().any(|a| a == "remote-add") && c.iter().any(|a| a == "--user")));

    let _ = fs::remove_dir_all(&tmp);
}

#[test]
fn live_host_flatpak_backend_indexes_real_flathub_appstream_and_hits_fast_warm_cache() {
    if !Path::new("/usr/bin/flatpak").is_file()
        || !Path::new("/var/lib/flatpak/appstream/flathub").exists()
    {
        return;
    }
    let tmp = std::env::temp_dir().join(format!("banyux_ah_live_fp_{}", std::process::id()));
    let _ = fs::remove_dir_all(&tmp);
    let fp = FlatpakBackend::new_host(tmp.clone());
    assert!(fp.is_available());

    let cold = fp
        .load_index()
        .expect("cold stream parse real flathub appstream");
    let desktop_count = cold
        .packages
        .iter()
        .filter(|p| p.kind == PackageKind::DesktopApp)
        .count();
    assert!(
        desktop_count > 500,
        "expected > 500 real Flathub desktop apps from host appstream.xml.gz, got {desktop_count}"
    );

    let t0 = Instant::now();
    let warm = fp.load_index().expect("warm cache read");
    let warm_ms = t0.elapsed().as_millis();
    assert_eq!(warm.packages.len(), cold.packages.len());
    assert!(
        warm_ms < 450,
        "warm flatpak index cache read took {warm_ms} ms (expected < 450 ms on Celeron N4020)"
    );

    let _ = fs::remove_dir_all(&tmp);
}
