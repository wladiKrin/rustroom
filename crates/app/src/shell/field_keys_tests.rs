//! A key that ends an edit in a Library text field belongs to the field: Enter commits the name and
//! Escape abandons it, and neither reaches the grid, Survey or Compare behind it.
//!
//! ⚠⚠ **Reported 2026-12-21 (Windows, v0.1.2):** Enter in the rail's "New collection" created the
//! collection AND opened the selected photo in Develop, as if the grid had been given the key. A
//! singleline `TextEdit` gives up the keyboard on Enter while it is being drawn, so a view drawn after
//! it found nothing focused — and the rail, the top bar's search field and the status row are all
//! drawn before the view. `keyboard_owner::typing` is the gate that fixes it.
//!
//! ⚠ Driven through the app's own frame, `eframe::App::ui`, never a view alone: the draw order IS the
//! bug, and a harness that draws one panel cannot see it.

use crate::{AppView, LibraryMode, RustroomApp};
use eframe::egui;

/// Wide enough for the rail, the top bar's search field and a grid beside them.
fn screen() -> egui::Rect {
    egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1440.0, 900.0))
}

/// One whole frame of the app, as eframe runs it.
fn run(app: &mut RustroomApp, ctx: &egui::Context, events: Vec<egui::Event>) -> egui::FullOutput {
    let mut frame = eframe::Frame::_new_kittest();
    ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(screen()),
            events,
            ..Default::default()
        },
        |ui| eframe::App::ui(app, ui, &mut frame),
    )
}

/// The Library's grid over three photos, the second and third selected (the second active), with the
/// rail's name fields open.
///
/// ⚠ TWO selected, not one: the grid's Escape keeps the active photo (`Selection::clear`), so over a
/// selection of one an Escape that reached the grid would change nothing a test could see.
fn library(ctx: &egui::Context) -> RustroomApp {
    let mut app = crate::test_app::for_test();
    app.view = AppView::Library;
    app.last_view = AppView::Library;
    app.library = Some(crate::test_app::library_of(3));
    crate::test_app::catalog_library(&mut app);
    let sel = &mut app.library.as_mut().unwrap().selection;
    sel.click(1);
    sel.toggle(2);
    let s = &mut app.settings.panel_sections;
    s.collections = true;
    s.smart = true;
    s.keywords = true;
    // The panels settle their widths over the first frames.
    for _ in 0..3 {
        run(&mut app, ctx, Vec::new());
    }
    app
}

/// The centre of the one text field whose hint `hint` accepts — found, never placed by hand.
fn field(app: &mut RustroomApp, ctx: &egui::Context, hint: impl Fn(&str) -> bool) -> egui::Pos2 {
    let out = run(app, ctx, Vec::new());
    let update = out
        .platform_output
        .accesskit_update
        .expect("the harness context has AccessKit on");
    let found: Vec<egui::Pos2> = update
        .nodes
        .iter()
        .filter(|(_, n)| n.placeholder().is_some_and(&hint))
        .filter_map(|(_, n)| n.bounds())
        .map(|b| egui::pos2((b.x0 + b.x1) as f32 / 2.0, (b.y0 + b.y1) as f32 / 2.0))
        .collect();
    assert_eq!(
        found.len(),
        1,
        "the sample: one such field drawn, {found:?}"
    );
    assert!(
        screen().contains(found[0]),
        "the field is off the harness screen at {:?} — a click would do nothing",
        found[0]
    );
    found[0]
}

/// Click into the field at `at`; it must hold the keyboard afterwards.
fn focus(app: &mut RustroomApp, ctx: &egui::Context, at: egui::Pos2) {
    let button = |pressed| egui::Event::PointerButton {
        pos: at,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    run(app, ctx, vec![egui::Event::PointerMoved(at), button(true)]);
    run(app, ctx, vec![button(false)]);
    assert!(
        ctx.memory(|m| m.focused()).is_some(),
        "the sample: the click gave the field the keyboard"
    );
}

/// One press of a bare key.
fn press(key: egui::Key) -> egui::Event {
    egui::Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::NONE,
    }
}

/// `text` typed as egui-winit reports it: each character's key press, then its text.
///
/// ⚠ The key presses matter: they are what a shortcut reads, and a text-only event list would pass
/// with every shortcut gate deleted.
fn typed(text: &str) -> Vec<egui::Event> {
    let mut out = Vec::new();
    for c in text.chars() {
        if let Some(key) = egui::Key::from_name(&c.to_ascii_uppercase().to_string()) {
            out.push(press(key));
        }
        out.push(egui::Event::Text(c.to_string()));
    }
    out
}

/// Type `text` into the focused field, then press `key`, a frame each, and draw one more.
fn type_then(app: &mut RustroomApp, ctx: &egui::Context, text: &str, key: egui::Key) {
    run(app, ctx, typed(text));
    run(app, ctx, vec![press(key)]);
    run(app, ctx, Vec::new());
}

/// Still the Library, in `mode`, with the fixture's selection — what a field's key must leave alone.
fn assert_untouched(app: &RustroomApp, mode: LibraryMode, what: &str) {
    assert!(
        app.view == AppView::Library,
        "{what}: the key left the Library"
    );
    assert_eq!(app.library_mode, mode, "{what}: the key changed the view");
    let lib = app.library.as_ref().unwrap();
    assert_eq!(
        (
            lib.selection.iter().collect::<Vec<_>>(),
            lib.selection.active()
        ),
        (vec![1, 2], Some(1)),
        "{what}: the key changed the selection"
    );
}

fn collection_names(app: &RustroomApp) -> Vec<String> {
    let cat = app.catalog.as_ref().unwrap();
    cat.collections()
        .unwrap()
        .into_iter()
        .map(|c| c.name)
        .collect()
}

/// ⚠⚠ The reported bug: Enter in "New collection" creates it and the Library stays.
#[test]
fn enter_in_new_collection_creates_it_and_stays_in_the_library() {
    let ctx = crate::test_ui::ctx();
    let mut app = library(&ctx);
    let at = field(&mut app, &ctx, |h| h == "New collection");
    focus(&mut app, &ctx, at);
    type_then(&mut app, &ctx, "Trips", egui::Key::Enter);
    assert_eq!(
        collection_names(&app),
        vec!["Trips".to_string()],
        "the sample: Enter created the collection"
    );
    assert_untouched(&app, LibraryMode::Grid, "Enter in New collection");
}

/// Escape abandons a field's text; it must not also clear the grid's selection, nor send Survey or
/// Compare back to the grid.
///
/// ⚠ egui drops the keyboard on Escape before the app draws anything, so this is the case a gate
/// reading only the live focus can never see.
#[test]
fn escape_in_a_field_stays_in_the_field() {
    for (hint, mode) in [
        ("New collection", LibraryMode::Grid),
        ("Search photos", LibraryMode::Grid),
        ("Search photos", LibraryMode::Survey),
        ("Search photos", LibraryMode::Compare),
    ] {
        let ctx = crate::test_ui::ctx();
        let mut app = library(&ctx);
        app.library_mode = mode;
        run(&mut app, &ctx, Vec::new());
        let at = field(&mut app, &ctx, |h| h.ends_with(hint));
        focus(&mut app, &ctx, at);
        type_then(&mut app, &ctx, "rust", egui::Key::Escape);
        assert!(
            ctx.memory(|m| m.focused()).is_none(),
            "{hint}, {mode:?}: the sample: Escape left the field"
        );
        assert_untouched(&app, mode, &format!("Escape in {hint}, {mode:?}"));
    }
}

/// A name full of shortcut keys is typed, not obeyed: `D` is Develop, `G` the grid, `C` Compare, `N`
/// Survey, a digit a rating, `P` and `X` flags.
///
/// ⚠ Asserted BEFORE the Enter, so this test fails on a letter that leaks and never on the Enter the
/// other tests own.
#[test]
fn a_name_full_of_shortcut_keys_is_typed_not_obeyed() {
    const NAME: &str = "Dogs Cats 5 px Nan";
    let ctx = crate::test_ui::ctx();
    let mut app = library(&ctx);
    let at = field(&mut app, &ctx, |h| h == "New collection");
    focus(&mut app, &ctx, at);
    run(&mut app, &ctx, typed(NAME));
    run(&mut app, &ctx, Vec::new());
    assert_eq!(
        app.new_collection, NAME,
        "the sample: every key reached the field"
    );
    assert_untouched(&app, LibraryMode::Grid, "typing a name");
    let lib = app.library.as_ref().unwrap();
    assert!(
        lib.marks
            .values()
            .all(|m| *m == catalog::db::Marks::default()),
        "a key typed into the field marked a photo: {:?}",
        lib.marks
    );
    run(&mut app, &ctx, vec![press(egui::Key::Enter)]);
    assert_eq!(collection_names(&app), vec![NAME.to_string()]);
}

/// The same row saves a smart collection: Enter saves it and the Library stays.
#[test]
fn enter_in_save_this_view_saves_it_and_stays_in_the_library() {
    let ctx = crate::test_ui::ctx();
    let mut app = library(&ctx);
    let at = field(&mut app, &ctx, |h| h == "Save this view");
    focus(&mut app, &ctx, at);
    type_then(&mut app, &ctx, "Recent", egui::Key::Enter);
    let saved = app.catalog.as_ref().unwrap().smart_collections().unwrap();
    assert_eq!(saved.len(), 1, "the sample: Enter saved the view");
    assert_untouched(&app, LibraryMode::Grid, "Enter in Save this view");
}

/// The keyword field keeps the keyboard after a tag, but an Enter in it EMPTY gives it up — and that
/// Enter reached the grid.
#[test]
fn enter_in_the_empty_keyword_field_stays_in_the_library() {
    let ctx = crate::test_ui::ctx();
    let mut app = library(&ctx);
    let at = field(&mut app, &ctx, |h| h == "Tag with a keyword");
    focus(&mut app, &ctx, at);
    type_then(&mut app, &ctx, "", egui::Key::Enter);
    assert_untouched(&app, LibraryMode::Grid, "Enter in the empty keyword field");
}

/// The keyword field's own Enter tags the selection and keeps the keyboard for the next keyword.
#[test]
fn enter_in_the_keyword_field_tags_and_stays_in_the_library() {
    let ctx = crate::test_ui::ctx();
    let mut app = library(&ctx);
    let at = field(&mut app, &ctx, |h| h == "Tag with a keyword");
    focus(&mut app, &ctx, at);
    type_then(&mut app, &ctx, "Beach", egui::Key::Enter);
    let kws = app.catalog.as_ref().unwrap().keywords().unwrap();
    assert!(
        kws.iter().any(|k| k.name == "Beach"),
        "the sample: Enter created the keyword"
    );
    assert_untouched(&app, LibraryMode::Grid, "Enter in the keyword field");
}

/// The top bar's search field is drawn before every Library view: Enter in it opened Develop from the
/// grid and from Survey, and moved Compare's border.
#[test]
fn enter_in_the_search_field_stays_in_every_view() {
    for mode in [LibraryMode::Grid, LibraryMode::Survey, LibraryMode::Compare] {
        let ctx = crate::test_ui::ctx();
        let mut app = library(&ctx);
        app.library_mode = mode;
        run(&mut app, &ctx, Vec::new());
        let border = app.compare_focus;
        let at = field(&mut app, &ctx, |h| h.ends_with("Search photos"));
        focus(&mut app, &ctx, at);
        type_then(&mut app, &ctx, "rust", egui::Key::Enter);
        assert_eq!(
            app.filter.text, "rust",
            "{mode:?}: the sample: the typing reached the field"
        );
        assert_untouched(&app, mode, &format!("Enter in the search field, {mode:?}"));
        assert_eq!(
            app.compare_focus, border,
            "{mode:?}: Enter moved Compare's border"
        );
    }
}

/// The Map's location field: Enter places the selection and the Map stays.
#[test]
fn enter_in_the_map_location_field_places_and_stays_in_the_map() {
    let ctx = crate::test_ui::ctx();
    let mut app = library(&ctx);
    app.library_mode = LibraryMode::Map;
    run(&mut app, &ctx, Vec::new());
    let at = field(&mut app, &ctx, |h| h == "Place or 38.80, -9.38");
    focus(&mut app, &ctx, at);
    type_then(&mut app, &ctx, "38.80, -9.38", egui::Key::Enter);
    let photo = app.library.as_ref().unwrap().entries[1].id.path.clone();
    assert!(
        app.catalog
            .as_ref()
            .unwrap()
            .location_of(&photo)
            .unwrap()
            .is_some(),
        "the sample: Enter placed the selected photo"
    );
    assert_untouched(&app, LibraryMode::Map, "Enter in the Map's location field");
}
