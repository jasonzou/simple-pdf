//! The simplified reader (TinyReader): it reads PDFs, and its editing and converting tools are
//! refused wherever they could be reached — the commands, the palette, the page menu, the
//! preferences and the control channel — while the reading ones still run.

use crate::control::{ControlClient, call, harness_on, new_app, ok};

use egui::{Key, Modifiers};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use pdfcraft_ui_egui::{Mode, PdfCraftApp};
use serde_json::json;

/// The app as tiny-reader's `main` starts it: reading, with no menus, no mode strip and no tools.
fn reader_app() -> PdfCraftApp {
    let mut app = new_app();
    app.mode = Mode::Read;
    app.default_mode = Mode::Read;
    app.right_panel_closed = true;
    app.reader_only = true;
    app
}

/// The reader with a two-page document open and the control channel attached.
fn reader() -> (Harness<'static, PdfCraftApp>, ControlClient) {
    harness_on(reader_app(), 2, 1400.0, 1.0)
}

/// The reader refuses the tools and modes of the groups it does without, and still reads.
#[test]
fn the_reader_refuses_the_editing_and_converting_tools() {
    let (mut h, c) = reader();
    // The workspace stays Read: no Edit, Convert, All tools or E-Sign mode to switch to, for this
    // session or as the default the next document opens in.
    for mode in ["edit", "convert", "all", "sign"] {
        assert!(call(&mut h, &c, "ui.set", json!({ "key": "mode", "value": mode })).is_err(), "the mode {mode} was taken");
    }
    ok(&mut h, &c, "ui.set", json!({ "key": "mode", "value": "read" }));
    assert_eq!(ok(&mut h, &c, "ui.state", json!({}))["mode"], "Read");
    assert!(call(&mut h, &c, "ui.set", json!({ "key": "default-mode", "value": "convert" })).is_err());
    ok(&mut h, &c, "ui.set", json!({ "key": "default-mode", "value": "read" }));
    // The commands of the Edit a PDF and Export a PDF groups are refused, saying why.
    for id in [
        "edit.edit_text",
        "edit.text",
        "edit.image",
        "edit.link",
        "edit.attach",
        "edit.watermark",
        "export.text",
        "export.docx",
        "export.image",
        "export.html",
    ] {
        let refusal = call(&mut h, &c, "ui.command", json!({ "id": id })).unwrap_err();
        assert!(refusal.contains("does not edit or convert"), "{id} was refused as: {refusal}");
    }
    // Their tools and dialogs, and the quick tools of the group, are refused as view options too.
    for value in ["edit", "export"] {
        assert!(call(&mut h, &c, "ui.set", json!({ "key": "tool", "value": value })).is_err(), "the tool {value} was taken");
    }
    ok(&mut h, &c, "ui.set", json!({ "key": "tool", "value": "organize" }));
    for value in ["edit-text", "add-text", "link"] {
        assert!(call(&mut h, &c, "ui.set", json!({ "key": "quick", "value": value })).is_err(), "the quick tool {value} was taken");
    }
    ok(&mut h, &c, "ui.set", json!({ "key": "quick", "value": "hand" }));
    for value in ["export-image", "export-text", "export-all-images", "watermark", "header-footer", "background"] {
        assert!(call(&mut h, &c, "ui.set", json!({ "key": "dialog", "value": value })).is_err(), "the dialog {value} opened");
    }
    // Read mode's own toggle, and the expanded All tools view, would leave the reader's workspace.
    let refusal = call(&mut h, &c, "ui.command", json!({ "id": "view.read_mode" })).unwrap_err();
    assert!(refusal.contains("only the Read mode"), "view.read_mode was refused as: {refusal}");
    assert!(call(&mut h, &c, "ui.set", json!({ "key": "tools", "value": "full" })).is_err());
    // And the reader still reads: pages, panels and find answer as before.
    ok(&mut h, &c, "ui.set", json!({ "key": "page", "value": "2" }));
    assert_eq!(ok(&mut h, &c, "ui.state", json!({}))["active"]["page"], 2);
    ok(&mut h, &c, "ui.set", json!({ "key": "panel", "value": "bookmarks" }));
    ok(&mut h, &c, "ui.set", json!({ "key": "find", "value": "Page" }));
}

/// The reader's palette lists no tool or command of the groups it does without, and the reading
/// commands it keeps.
#[test]
fn the_readers_palette_lists_no_editing_or_converting() {
    let (mut h, _c) = reader();
    h.key_press_modifiers(Modifiers::COMMAND, Key::K);
    h.run_steps(3);
    h.event(egui::Event::Text("export".into()));
    h.run_steps(2);
    // The measure group's "Export data" and "Export measurements" stay; the Export a PDF group's
    // tools and the File ▸ Export commands do not.
    for absent in ["Export a PDF", "Export to"] {
        assert!(
            h.query_all_by(|n| n.role() == egui::accesskit::Role::ListBoxOption && n.label().is_some_and(|l| l.contains(absent))).next().is_none(),
            "the reader's palette offers {absent}"
        );
    }
    h.key_press(Key::Escape);
    h.run_steps(2);
    h.key_press_modifiers(Modifiers::COMMAND, Key::K);
    h.run_steps(3);
    h.event(egui::Event::Text("rotate pages clockwise".into()));
    h.run_steps(2);
    assert!(
        h.query_all_by(|n| n.role() == egui::accesskit::Role::ListBoxOption && n.label().is_some_and(|l| l.starts_with("Rotate pages clockwise")))
            .next()
            .is_some(),
        "the reading commands are still in the reader's palette"
    );
}

/// The reader's page menu keeps the reading rows and leaves the editing and converting ones out.
#[test]
fn the_readers_page_menu_leaves_the_editing_and_converting_tools_out() {
    let (mut h, _c) = reader();
    let page = h.state().views[0].page_screen_rect(0).expect("on screen");
    // A fit-width page is taller than the window: press on its visible top, not its centre.
    let at = egui::pos2(page.center().x, page.min.y + 40.0);
    h.hover_at(at);
    h.run_steps(1);
    h.event(egui::Event::PointerButton { pos: at, button: egui::PointerButton::Secondary, pressed: true, modifiers: Default::default() });
    h.event(egui::Event::PointerButton { pos: at, button: egui::PointerButton::Secondary, pressed: false, modifiers: Default::default() });
    h.run_steps(2);
    for item in ["Edit this PDF", "Add text", "Add image", "Export this PDF"] {
        assert!(h.query_all_by_label(item).next().is_none(), "the reader's page menu offers {item}");
    }
    for item in ["Add bookmark", "Delete page", "Take a snapshot", "Find text or tools", "Document properties…"] {
        assert!(h.query_all_by_label(item).next().is_some(), "the reader's page menu keeps {item}");
    }
}

/// The reader's Preferences offer only the Read workspace mode, so a document can never be set to
/// open into a workspace the reader refuses.
#[test]
fn the_readers_default_workspace_mode_is_only_read() {
    use egui::accesskit::Role;
    let (mut h, c) = reader();
    ok(&mut h, &c, "ui.set", json!({ "key": "dialog", "value": "preferences" }));
    h.run_steps(3);
    for role in [Role::RadioGroup, Role::ComboBox] {
        if h.query_by_role_and_label(role, "Default workspace mode").is_some() {
            h.get_by_role_and_label(role, "Default workspace mode").scroll_to_me();
            h.run_steps(4);
            h.get_by_role_and_label(role, "Default workspace mode").click();
            h.run_steps(3);
            break;
        }
    }
    assert!(h.query_all_by_role_and_label(Role::ListBoxOption, "Read").next().is_some(), "Read is offered");
    for mode in ["All tools", "Edit", "Convert", "E-Sign"] {
        assert!(h.query_all_by_role_and_label(Role::ListBoxOption, mode).next().is_none(), "{mode} is offered to the reader");
    }
}
