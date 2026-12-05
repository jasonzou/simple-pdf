//! The top slot: the menus, the mode strip, the document's view controls and the document buttons, then the
//! command palette over them.

use std::borrow::Cow;
use std::cell::RefCell;

use craft::behavior::{DisplayOrder, IconId, ItemSource, SelectionChange};
use craft::keymap::CommandRef;
use craft::ui::bars::{Bar, BarKind};
use craft::ui::buttons::IconButton;
use craft::ui::contract::{Bind, CollectionEvent, Gap, Show as _, ShowCollection as _, ShowContainer as _};
use craft::ui::layout_components::{Row, Stack};
use craft::ui::menu::HelpEntry;
use craft::ui::patterns::panels::CommandPalette;
use craft::ui::tabs::{Tab, TabKind, TabStrip};

use pdfcraft_engine::catalog::{Availability, TOOL_GROUPS};

use super::view_rail;
use crate::{Mode, PdfCraftApp};

/// The modes the strip offers. Read is a View command, not a tab.
const MODES: [(Mode, &str); 4] = [(Mode::AllTools, "All tools"), (Mode::Edit, "Edit"), (Mode::Convert, "Convert"), (Mode::Sign, "E-Sign")];

/// The mode labels, keyed by position.
struct ModeTabs;

impl DisplayOrder<usize> for ModeTabs {
    fn len(&self) -> usize {
        MODES.len()
    }

    fn key(&self, at: usize) -> usize {
        at
    }

    fn index_of(&self, key: &usize) -> Option<usize> {
        (*key < MODES.len()).then_some(*key)
    }

    fn text(&self, at: usize) -> Option<Cow<'_, str>> {
        MODES.get(at).map(|(_, label)| Cow::Borrowed(tl!(*label)))
    }
}

impl ItemSource<usize> for ModeTabs {}

/// The first `width` points of `room` along its reading direction, from its top and no taller than a bar: a room
/// content is laid out in, whose height comes from the content.
fn leading(room: egui::Rect, width: f32, tall: f32, rtl: bool) -> egui::Rect {
    let (left, right) = if rtl { (room.max.x - width, room.max.x) } else { (room.min.x, room.min.x + width) };
    egui::Rect::from_min_max(egui::pos2(left, room.min.y), egui::pos2(right, room.min.y + tall))
}

/// Draw the menus, the mode strip, the view controls and the document buttons after it, then the command palette
/// over them.
pub(super) fn show(app: &mut PdfCraftApp, ui: &mut egui::Ui) {
    let ctx = ui.ctx().clone();
    let hidden = app.hidden_interface();
    let menus = app.native_menu.is_none() && !hidden.menubar && !app.reader_only;
    // The document may hide the tools (`crate::viewer_prefs`): the mode strip and the buttons.
    let tools = !hidden.toolbar && !app.reader_only;
    // The mode picked on the strip this pass: the bar's end group holds the app while the bar shows, so the pick is
    // switched to once the bar is done.
    let picked = RefCell::new(None);
    Stack::new().fill_width().show(ui, |ui, _| {
        let sizes = view_rail::Sizes::of(ui);
        let rtl = ui.layout().prefer_right_to_left();
        let layout = view_rail::Layout::of(ui.available_width(), &sizes, menus, tools, view_rail::shown(app), !hidden.toolbar);
        let end = layout.fit.end_width(&sizes);
        let shown = MODES.iter().position(|(mode, _)| *mode == app.mode);
        if layout.bar > 0.0 {
            Row::new().fill_width().gap(Gap::None).show(ui, |ui, _| {
                // The menus keep what the bar leaves them of the slot, and fold the titles that don't fit into "⋯".
                if menus {
                    let room = leading(ui.available_rect_before_wrap(), ui.available_width() - layout.bar, sizes.tall(), rtl);
                    // Given its room's width, the bar folds the titles that don't fit; the room is as tall as the titles.
                    ui.scope_builder(egui::UiBuilder::new().max_rect(room), |ui| {
                        Stack::new().fill_width().show(ui, |ui, _| app.menu_bar_ui(ui));
                    });
                }
                // The bar has the rest of the row: its body is the strip's, and its end group takes what is left.
                let rest = ui.available_rect_before_wrap();
                let room = egui::Rect::from_min_max(rest.min, egui::pos2(rest.max.x, rest.min.y + sizes.tall()));
                ui.scope_builder(egui::UiBuilder::new().max_rect(room), |ui| {
                    let group = if layout.own_row || end == 0.0 { 0.0 } else { sizes.end_gap + end };
                    let strip_room = (ui.available_width() - 2.0 * sizes.bar_pad - group).max(0.0);
                    let mut bar = Bar::new(tl!("Modes"), BarKind::Tool);
                    if group > 0.0 {
                        bar = bar.trailing(|ui, _| end_group(ui, app, layout.fit, &sizes));
                    }
                    bar.show(ui, |ui, _| {
                        if !tools || strip_room <= 0.0 {
                            return;
                        }
                        // The bar lays its body out along an unbounded row, where the strip would take its natural
                        // length over the end group. Shown in the room the group leaves, it folds the modes that
                        // don't fit into its overflow button and keeps the current one.
                        let line = leading(ui.max_rect(), strip_room, ui.max_rect().max.y - ui.max_rect().min.y, rtl);
                        ui.scope_builder(egui::UiBuilder::new().max_rect(line), |ui| {
                            Stack::new().fill_width().show(ui, |ui, _| {
                                let strip = TabStrip::new(tl!("Modes")).kind(TabKind::Text).natural_height(true);
                                let strip = match shown {
                                    Some(at) => strip.shown(at),
                                    None => strip,
                                };
                                let out = strip.show_items(ui, &ModeTabs, &mut |key, _| Tab::new(tl!(MODES[*key % MODES.len()].1)));
                                if let Some((mode, _)) = out.picked.as_ref().and_then(|at| MODES.get(*at)) {
                                    *picked.borrow_mut() = Some(*mode);
                                }
                                for event in out.response.events {
                                    if let CollectionEvent::Selection(SelectionChange::Set(keys)) = event
                                        && let Some((mode, _)) = keys.last().and_then(|at| MODES.get(*at))
                                    {
                                        *picked.borrow_mut() = Some(*mode);
                                    }
                                }
                            });
                        });
                    });
                });
            });
        }
        if layout.own_row {
            Bar::new(tl!("View controls"), BarKind::Tool).trailing(|ui, _| end_group(ui, app, layout.fit, &sizes)).show(ui, |_, _| {});
        }
    });
    if let Some(mode) = picked.into_inner() {
        app.switch_mode(&ctx, mode, true);
    }
    if app.palette_open {
        let ctx = ui.ctx().clone();
        let entries = palette_entries(app, &ctx);
        CommandPalette::new(tl!("Find tools and commands"), &entries, Bind::bound(&mut app.palette_open)).show(ui);
    }
}

/// The bar's end group: the view controls `fit` names, then the document buttons.
fn end_group(ui: &mut egui::Ui, app: &mut PdfCraftApp, fit: view_rail::Fit, sizes: &view_rail::Sizes) {
    view_rail::show(app, ui, fit, sizes);
    if fit.documents {
        IconButton::command(IconId::new("info"), "file.properties").show(ui);
        IconButton::command(IconId::new("save"), "file.save").show(ui);
        IconButton::command(IconId::new("printer"), "print.dialog").show(ui);
    }
}

/// What the palette searches: the menus' commands, each ready tool group, and the catalogue items
/// that are not commands of their own. The reader's palette leaves the groups it does without
/// (page editing, conversion) out, and the menu commands that belong to them.
fn palette_entries(app: &PdfCraftApp, ctx: &egui::Context) -> Vec<HelpEntry> {
    let mut entries = app.menu_bar(ctx).help_entries(crate::menus::shell_target(ctx), &crate::menus::layout_options());
    if app.reader_only {
        entries.retain(|entry| !app.reader_refuses(entry.command().id.as_str()));
    }
    for group in TOOL_GROUPS {
        if app.reader_only && crate::commands::READER_WITHOUT.contains(&group.id) {
            continue;
        }
        if group.availability == Availability::Ready {
            let select = CommandRef::with_params("tool.group", serde_json::json!({ "group": group.id }));
            entries.push(HelpEntry::new(select, tl!(group.label)).with_path([tl!("Tool")]));
        }
        for section in group.sections {
            for item in section.items {
                if item.availability == Availability::Ready && pdfcraft_engine::commands::command(item.command).is_none() {
                    entries.push(HelpEntry::new(item.command, tl!(item.label)).with_path([tl!(group.label)]));
                }
            }
        }
    }
    entries
}
