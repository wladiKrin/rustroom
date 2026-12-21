//! Whose this frame's keys are: a text field that held the keyboard when the frame began keeps them.
//!
//! ⚠⚠ **Reported 2026-12-21 (Windows, v0.1.2):** Enter in the rail's "New collection" created the
//! collection AND opened the selected photo in Develop. The views gated their keys on
//! `memory().focused()`, read live — and a singleline `TextEdit` gives up the keyboard on Enter
//! *while it is drawn*, without consuming the key, so a view drawn after it found nothing focused and
//! took the Enter as its own. The rail, the top bar's search field and the status row are all drawn
//! before the grid, Survey and Compare. egui also drops the keyboard on Escape before the app draws
//! anything, so an Escape that left a field cleared the grid's selection too.
//!
//! ⚠ The rule, once: a key is a view's only when no widget has the keyboard now AND none held it when
//! this frame began. egui keeps "focused when the frame began" to itself, so [`note`] records, as each
//! frame ends, which widget holds the keyboard, and [`typing`] asks egui whether that widget still
//! counted as focused when this frame began (`had_focus_last_frame`) — a widget egui dropped between
//! the frames, because it was not drawn again, therefore swallows nothing.
//!
//! ⚠ Not a consumed key per field: a gate in every field that can let go on Enter or Escape is a list,
//! and the keyword field, the search field and the top bar's rename each let go by a different path.

use eframe::egui;

/// Where [`note`] keeps the widget that held the keyboard as the last frame ended.
fn slot() -> egui::Id {
    egui::Id::new("keyboard_owner::held")
}

/// Record which widget holds the keyboard as the frame ends. ⚠ Called once per frame, LAST — after
/// the views and the dialogs — by the app's frame (`shell`).
pub(crate) fn note(ctx: &egui::Context) {
    let held = ctx.memory(|m| m.focused());
    ctx.data_mut(|d| d.insert_temp(slot(), held));
}

/// Whether this frame's keys belong to a text field rather than to a view's shortcuts: a widget has
/// the keyboard now, or held it when the frame began and let go of it on this frame's Enter or Escape.
pub(crate) fn typing(ctx: &egui::Context) -> bool {
    let held: Option<egui::Id> = ctx.data_mut(|d| d.get_temp(slot())).flatten();
    ctx.memory(|m| m.focused().is_some() || held.is_some_and(|id| m.had_focus_last_frame(id)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn press(key: egui::Key) -> egui::Event {
        egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        }
    }

    /// One frame: a field (drawn while `draw_field`), then what a view drawn after it reads.
    fn frame(
        ctx: &egui::Context,
        text: &mut String,
        draw_field: bool,
        focus: bool,
        events: Vec<egui::Event>,
    ) -> bool {
        let mut typing_after = false;
        let _ = ctx.run_ui(
            egui::RawInput {
                events,
                ..Default::default()
            },
            |ui| {
                if draw_field {
                    let r = ui.add(egui::TextEdit::singleline(text));
                    if focus {
                        r.request_focus();
                    }
                }
                typing_after = typing(ui.ctx());
                note(ui.ctx());
            },
        );
        typing_after
    }

    /// ⚠⚠ Both halves of the gate, each against the case it exists for: Enter gives the keyboard up
    /// mid-frame and Escape before the frame, and a view after the field must still call it typing —
    /// then, a frame later, the keys are the view's again, or the gate would only ever swallow.
    #[test]
    fn a_key_that_leaves_a_field_is_the_fields_and_the_next_is_the_views() {
        for key in [egui::Key::Enter, egui::Key::Escape] {
            let ctx = egui::Context::default();
            let mut text = String::new();
            assert!(
                !frame(&ctx, &mut text, true, false, Vec::new()),
                "the sample: nothing focused"
            );
            assert!(
                frame(&ctx, &mut text, true, true, Vec::new()),
                "{key:?}: the field has it"
            );
            assert!(
                frame(&ctx, &mut text, true, false, Vec::new()),
                "{key:?}: and keeps it"
            );
            assert!(
                frame(&ctx, &mut text, true, false, vec![press(key)]),
                "{key:?}: the key that left the field reached the view"
            );
            assert!(
                ctx.memory(|m| m.focused()).is_none(),
                "{key:?}: the sample: the key left the field"
            );
            assert!(
                !frame(&ctx, &mut text, true, false, vec![press(key)]),
                "{key:?}: the next key is the view's"
            );
        }
    }

    /// A field that vanishes while focused swallows no key: egui drops its focus as that frame ends,
    /// and the next frame's keys are the view's.
    #[test]
    fn a_field_that_disappears_swallows_nothing() {
        let ctx = egui::Context::default();
        let mut text = String::new();
        frame(&ctx, &mut text, true, true, Vec::new());
        assert!(
            frame(&ctx, &mut text, true, false, Vec::new()),
            "the sample: focused"
        );
        // Gone: egui keeps its focus through this frame and drops it at the frame's end.
        frame(&ctx, &mut text, false, false, Vec::new());
        assert!(
            !frame(&ctx, &mut text, false, false, vec![press(egui::Key::Enter)]),
            "a field no longer drawn kept the keys"
        );
    }
}
