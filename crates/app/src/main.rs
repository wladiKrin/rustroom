//! The binary's root: the module list, the constants several modules share, and `fn main` — **and
//! nothing else**.
//!
//! ⚠⚠ `main.rs` reached 4,375 lines one reasonable-seeming addition at a time. The rule that
//! replaced it: **the state is defined in [`app`] and [`session`] and built in [`bootstrap`]; this
//! file holds only what every module shares.** Behaviour lives in a topic module beside it. An
//! inherent impl only has to be in the same *crate*, not the same module, so a method moves with
//! `self` staying `self` and no call site changes — which is why there is no excuse for adding one
//! here.
//!
//! | Where | What |
//! |---|---|
//! | [`app`] / [`session`] | the application's state / the photo open in Develop |
//! | [`bootstrap`] | building the application at startup: stores, workers, first values |
//! | [`session_flow`] | opening a photo, the decode handover, the full-resolution upgrade, the per-frame pumps |
//! | [`sources`] | folders, All Photos, collections, keywords |
//! | [`smart_sources`] | the two query-driven sources: dates and smart collections |
//! | [`library_state`] | the loaded library's derived state, sorting and rebuilds |
//! | [`catalog_ops`] | keywords, collection membership, marks, rules, restoring a deletion |
//! | [`copies`] / [`snapshots`] | virtual copies and naming / named saved states |
//! | [`transfer`] | copy/paste, presets and sync |
//! | [`export_flow`] | driving the export worker |
//! | [`undo`] | walking the action log |
//! | [`settings_apply`] | applying a settings change to the running app |
//! | [`interaction`] | tool, rotate, arrow and guide gestures |
//! | [`decode`] | decoding a file, and the workers that do it off the UI thread |
//!
//! egui lives in the bin modules only — `theme`, `modals`, `develop`, `library`, `filmstrip`,
//! `thumb`, `shell`. Anything testable without a window belongs in the lib (`lib.rs`).

// v0.1: a GUI program on Windows — no console window beside it (`rustroom_app::console`).
#![cfg_attr(windows, windows_subsystem = "windows")]

use eframe::egui;
use rustroom_app::photo_id::PhotoId;
use std::time::{Duration, Instant};

mod ai_flow;
mod anchor_flow;
mod app;
mod bootstrap;
mod camera_look_flow;
mod catalog_ops;
#[cfg(test)]
mod catalog_scale;
mod collection_ops;
mod collections_panel;
mod commands;
mod copies;
mod date_rows;
mod decode;
mod denoise_flow;
mod develop;
#[cfg(target_os = "macos")]
mod display_colorspace;
mod display_flow;
mod dust_flow;
mod export_flow;
mod face_ops;
mod filmstrip;
mod folder_rows;
mod hdr_flow;
#[cfg(test)]
mod hover_coverage;
mod immich_flow;
mod immich_panel;
mod import_flow;
mod interaction;
mod keyboard_owner;
mod keyword_field;
mod keyword_ops;
mod keyword_rows;
mod library;
mod library_state;
mod list_row;
mod location_ops;
mod map_menu;
mod map_view;
mod menu_bar;
mod merge_queue;
mod modals;
mod move_flow;
mod multi;
mod name_edit;
#[cfg(target_os = "macos")]
mod native_menu;
mod pano_flow;
mod people_flow;
mod people_rail;
mod people_view;
mod place;
mod preset_ops;
mod preview_flow;
mod print_flow;
mod publish_flow;
mod publish_panel;
mod removal_flow;
mod rename_flow;
mod segmented;
mod send_flow;
mod session;
mod session_flow;
mod settings_apply;
mod shell;
mod side_panel;
mod smart_sources;
mod snapshots;
mod source_refresh;
mod sources;
mod stack_ops;
mod start_page;
mod start_page_maps;
mod status_bar;
mod status_immich;
#[cfg(test)]
mod test_app;
#[cfg(test)]
mod test_ui;
mod tether_flow;
mod theme;
mod thumb;
mod transfer;
mod undo;
mod update_flow;

use modals::Modal;

pub(crate) use app::{AppView, LibraryMode, RustroomApp};
pub(crate) use develop::canvas_geom::rects_around;
pub(crate) use library_state::{Library, LibrarySource};
pub(crate) use session::{PendingOpen, Session};

pub(crate) use rustroom_app::view_region::PREVIEW_MAX_DIM;
/// How long the selection must sit still before we commit to a decode. Holding an arrow key
/// therefore starts zero decodes until you settle.
const DECODE_DEBOUNCE: Duration = Duration::from_millis(180);

/// Milliseconds since the process started, for the `RUSTROOM_DEBUG_RENDER` open-path trace.
fn debug_ms() -> f64 {
    static START: std::sync::LazyLock<Instant> = std::sync::LazyLock::new(Instant::now);
    START.elapsed().as_secs_f64() * 1e3
}
/// Superseded decodes are abandoned rather than aborted, so cap how many run at once.
const MAX_CONCURRENT_DECODES: usize = 2;

/// One at a time: a full-resolution decode holds a 313 MB buffer, and two in flight would be
/// 626 MB of transient allocation for no gain.
const MAX_CONCURRENT_FULL_DECODES: usize = 1;
/// Recently viewed photos kept decoded in memory (~85 MB each).
const BUFFER_CACHE_CAP: usize = 3;
/// GPU memory for preview textures (M9.14): six 26-Mpx RGBA pictures — the on-screen window
/// plus the neighbours fetched ahead (Develop's filmstrip pair, Compare's two candidates).
const PREVIEW_TEXTURE_BUDGET: usize = 6 * 52 * 1024 * 1024;

fn main() -> eframe::Result<()> {
    rustroom_app::app_bundle::point_libraries_inside();
    rustroom_app::console::attach_to_parent();
    let (rgba, width, height) = rustroom_app::app_icon::rgba();
    let mut native_options = eframe::NativeOptions {
        renderer: eframe::Renderer::Wgpu,
        // The app id is the Wayland app id AND X11's `WM_CLASS` class (winit's `with_name`; seen on
        // i3: `WM_CLASS = "", "io.github.wladikrin.Rustroom"`, the instance left empty by egui-winit),
        // which the desktop file's `StartupWMClass` matches; eframe's other use of it, the persistence
        // folder, is off (no `persistence` feature).
        viewport: egui::ViewportBuilder::default()
            .with_icon(egui::IconData {
                rgba,
                width,
                height,
            })
            .with_app_id(rustroom_app::app_icon::APP_ID),
        ..Default::default()
    };
    // ⚠ MEASUREMENT SWITCH (2026-09-29): `RUSTROOM_DEBUG_WINDOW=1440x875` opens the window at that
    // inner size, top left of the main display — how the design language's "nothing overlaps on a
    // 13-inch MacBook Pro" is checked. The window ignores Accessibility resizes, and macOS
    // otherwise restores whatever size the last instance closed at.
    if let Some((w, h)) = std::env::var("RUSTROOM_DEBUG_WINDOW")
        .ok()
        .and_then(|v| rustroom_app::bar_plan::parse_size(&v))
    {
        native_options.viewport = native_options
            .viewport
            .with_inner_size([w, h])
            .with_position([0.0, 25.0]);
    }
    eframe::run_native(
        "Rustroom",
        native_options,
        Box::new(|cc| Ok(Box::new(RustroomApp::new(cc)))),
    )
}
