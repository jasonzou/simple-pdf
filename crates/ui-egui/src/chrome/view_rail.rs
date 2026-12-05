//! The view controls of the active document, at the end of the mode bar: the page box, the view history, page
//! stepping, zoom, fit, rotation, the page display menu and the navigation rail's side. As the bar runs out of room
//! the controls give way (see [`Fit`]) and the mode strip folds; the page box, page stepping and the zoom box stay, on
//! a row of their own when the strip's tabs leave them no room beside them (see [`Layout`]).

use craft::behavior::kurbo::Size;
use craft::behavior::{DockSide, IconId};
use craft::pages::PageDisplay;
use craft::theme::TypeRole;
use craft::ui::buttons::IconButton;
use craft::ui::contract::{Bind, PopupKind, Props as _, Show as _, ShowContainer as _, Trigger};
use craft::ui::display::Text;
use craft::ui::menu::{Menu, MenuItem};
use craft::ui::runtime::{env::Env, focus};
use craft::ui::text::{TextField, ZoomField, ZoomScale};
use egui::Ui;

use crate::PdfCraftApp;

/// The widths the bar's controls take, from the theme's sizes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Sizes {
    /// A standard control's height, and an icon button's width.
    pub control: f32,
    /// The page box and the zoom box.
    pub field: f32,
    /// Between two controls of the bar's end group.
    pub gap: f32,
    /// The bar's padding at each of its ends, and the gap between its body and its end group.
    pub bar_pad: f32,
    pub end_gap: f32,
}

/// Every mode's tab, in control sizes.
const STRIP_WHOLE: f32 = 7.6;
/// The current mode's tab and the overflow button of the modes that don't fit beside it, in control sizes.
const STRIP_LEAST: f32 = 3.4;
/// The menu bar's titles, and the one button they fold into, in control sizes.
const MENU_TITLES: f32 = 11.0;
const MENU_BUTTON: f32 = 3.4;

impl Sizes {
    pub(crate) fn of(ui: &Ui) -> Self {
        let tokens = &Env::of(ui).tokens;
        Self {
            control: tokens.size.control.md,
            field: tokens.size.length.number.sm,
            gap: tokens.space.gap.row,
            bar_pad: tokens.space.pad.control,
            end_gap: tokens.space.gap.stack,
        }
    }

    /// A height no bar is taller than, for a room its content is laid out in.
    pub(crate) fn tall(self) -> f32 {
        6.0 * self.control
    }

    /// The width a bar's parts share: the bar's, inside its padding.
    pub(crate) fn inner(self, width: f32) -> f32 {
        (width - 2.0 * self.bar_pad).max(0.0)
    }

    /// The strip's room with every mode's tab.
    pub(crate) fn strip_whole(self) -> f32 {
        STRIP_WHOLE * self.control
    }

    /// The strip's least room: the current mode's tab and its overflow button.
    pub(crate) fn strip_least(self) -> f32 {
        STRIP_LEAST * self.control
    }

    /// The menu bar's titles, and the least room it folds into: its one button.
    pub(crate) fn menu_titles(self) -> f32 {
        MENU_TITLES * self.control
    }

    pub(crate) fn menu_button(self) -> f32 {
        MENU_BUTTON * self.control
    }

    /// What the end group's controls have in a bar `bar` wide beside a strip `strip` wide: inside the bar's padding,
    /// past the gap to the group.
    pub(crate) fn group(self, bar: f32, strip: f32) -> f32 {
        (bar - 2.0 * self.bar_pad - self.end_gap - strip).max(0.0)
    }
}

/// What the mode bar's end group shows. As the bar runs out of room the view controls give way in the order the
/// fields are listed, `side` first.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Fit {
    /// The page box, page stepping and the zoom box: the document's view controls are shown.
    pub view: bool,
    /// Zoom out and zoom in.
    pub zoom_buttons: bool,
    pub fit: bool,
    pub rotate: bool,
    /// Properties, Save and Print.
    pub documents: bool,
    /// Previous view and next view.
    pub history: bool,
    /// The page's position ("3/180") beside a page box that shows a label.
    pub position: bool,
    pub display: bool,
    /// The button that docks the navigation rail on the other side.
    pub side: bool,
}

/// What a group of the end group's controls needs shown.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Needs {
    /// The view controls are shown.
    View,
    /// The document buttons may show.
    Documents,
}

/// One control of the end group: when it is needed, and the field of a `Fit` it sets.
type Control = (Needs, fn(&mut Fit));

/// The controls after the page box, page stepping and the zoom box, most needed first.
const GROUPS: [Control; 8] = [
    (Needs::View, |fit| fit.zoom_buttons = true),
    (Needs::View, |fit| fit.fit = true),
    (Needs::View, |fit| fit.rotate = true),
    (Needs::Documents, |fit| fit.documents = true),
    (Needs::View, |fit| fit.history = true),
    (Needs::View, |fit| fit.position = true),
    (Needs::View, |fit| fit.display = true),
    (Needs::View, |fit| fit.side = true),
];

impl Fit {
    /// The page box, page stepping and the zoom box.
    pub(crate) fn core(sizes: &Sizes) -> f32 {
        Fit { view: true, ..Fit::default() }.end_width(sizes)
    }

    /// What fits in `room`. `view` says whether the document's view controls are shown at all and `documents` whether
    /// the document buttons may be. The controls join in the order [`GROUPS`] lists them, each waiting for the one
    /// before it, so a control never gives way to one needed less.
    pub(crate) fn in_room(room: f32, sizes: &Sizes, view: bool, documents: bool) -> Self {
        let mut fit = Fit { view, ..Fit::default() };
        for (needs, join) in GROUPS {
            let allowed = match needs {
                Needs::View => view,
                Needs::Documents => documents,
            };
            let mut next = fit;
            join(&mut next);
            if !allowed {
                continue;
            }
            if next.end_width(sizes) > room {
                break;
            }
            fit = next;
        }
        fit
    }

    /// The width the end group takes: each field and button it shows, and a gap between two of them.
    pub(crate) fn end_width(self, sizes: &Sizes) -> f32 {
        let fields = 2 * self.view as usize + self.position as usize;
        let buttons = 2 * self.view as usize
            + 2 * self.zoom_buttons as usize
            + self.fit as usize
            + self.rotate as usize
            + 3 * self.documents as usize
            + 2 * self.history as usize
            + self.display as usize
            + self.side as usize;
        let count = fields + buttons;
        if count == 0 { 0.0 } else { fields as f32 * sizes.field + buttons as f32 * sizes.control + (count - 1) as f32 * sizes.gap }
    }
}

/// Where the mode bar's parts go in a slot [`Layout::of`] lays out.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Layout {
    /// What the end group shows: on the bar's row, or on the row the view controls take under it.
    pub fit: Fit,
    /// The bar's row, without the end group when the view controls took their own: what the bar asks of the slot, and
    /// the menus keep the rest. Nothing when the bar has nothing to show.
    pub bar: f32,
    /// The view controls take a row of their own under the strip's.
    pub own_row: bool,
}

impl Layout {
    /// The bar in a slot `width` wide. `menus` and `tools` say whether the menu bar and the mode strip are shown,
    /// `view` whether the document's view controls are and `documents` whether the document buttons may be.
    ///
    /// The bar asks for what it shows, and the menus keep the rest of the slot. While the strip's every tab, the page
    /// box, page stepping and the zoom box fit on the bar's row beside the menu titles, the other controls join in
    /// their order as room is left; once they don't, the view controls take a row of their own under the strip's,
    /// where the whole width is theirs.
    pub(crate) fn of(width: f32, sizes: &Sizes, menus: bool, tools: bool, view: bool, documents: bool) -> Self {
        let strip = if tools { sizes.strip_whole() } else { 0.0 };
        // What the bar may ask with the menu titles shown.
        let titled = match menus {
            true => (width - sizes.menu_titles()).max(0.0),
            false => width,
        };
        let room = sizes.group(titled, strip);
        let fit = Fit::in_room(room, sizes, view, documents);
        if !view || room >= Fit::core(sizes) {
            // A bar with nothing to show asks for nothing.
            let bar = match tools || fit.end_width(sizes) > 0.0 {
                true => 2.0 * sizes.bar_pad + strip + if fit.end_width(sizes) > 0.0 { sizes.end_gap + fit.end_width(sizes) } else { 0.0 },
                false => 0.0,
            };
            return Self { fit, bar, own_row: false };
        }
        // The strip keeps the bar's row: whole while the menus keep room for their button beside it, folded to its
        // least otherwise.
        let button = if menus { sizes.menu_button() } else { 0.0 };
        let strip = match tools {
            true if width - 2.0 * sizes.bar_pad - sizes.strip_whole() >= button => sizes.strip_whole(),
            true => sizes.strip_least(),
            false => 0.0,
        };
        // Without the strip the row is the menus' own: the bar asks for nothing on it.
        let bar = match tools {
            true => 2.0 * sizes.bar_pad + strip,
            false => 0.0,
        };
        Self { fit: Fit::in_room(sizes.inner(width), sizes, view, documents), bar, own_row: true }
    }
}

/// Whether the mode bar has view controls to show: the active document has a current page, and its tab doesn't hide
/// the window controls.
pub(crate) fn shown(app: &PdfCraftApp) -> bool {
    !app.hidden_interface().window_ui
        && app.active_ids().is_some_and(|(index, id)| {
            let current = app.views.get(index).map(|view| view.current());
            current.is_some_and(|current| app.session.get(id).is_some_and(|doc| doc.info.pages.get(current).is_some()))
        })
}

/// Shows the view controls `fit` names, each the width `sizes` gives it, in a row at `ui`; nothing without an active
/// document or a current page.
pub(crate) fn show(app: &mut PdfCraftApp, ui: &mut Ui, fit: Fit, sizes: &Sizes) {
    if !fit.view {
        return;
    }
    let Some((index, id)) = app.active_ids() else { return };
    let Some(doc) = app.session.get(id) else { return };
    let page_count = doc.info.pages.len();
    let labels: Vec<String> = doc.info.pages.iter().map(|p| p.label.clone()).collect();
    let rail_on_right = app.rail_side == DockSide::End;
    let Some(view) = app.views.get_mut(index) else { return };
    let current = view.current();
    // Without a current page there is nothing to view or zoom.
    let Some(page) = doc.info.pages.get(current) else { return };
    let page_size = Size::new(f64::from(page.width.max(1.0)), f64::from(page.height.max(1.0)));

    let field_size = egui::vec2(sizes.field, sizes.control);
    // Taken once, in the pass that shows the field, also while the field is not focused.
    let reselect = std::mem::take(&mut view.page_input_reselect);
    let input_id = view.page_input_id();
    let (field_rect, _) = ui.allocate_exact_size(field_size, egui::Sense::hover());
    let edit = TextField::new("Current page", Bind::bound(&mut view.page_input))
        .id(input_id)
        .select_on_focus()
        .select_all(reselect)
        .submits()
        .show_at(ui, field_rect);
    if !edit.events.is_empty() {
        view.page_input_draft = true;
    }
    if edit.submitted {
        let typed = view.page_input.clone();
        view.go_to_typed(&typed, &labels);
        view.page_input_draft = false;
    }
    if edit.escaped {
        view.page_input_draft = false;
    }
    // Navigation updates the box, never text being typed into it: the field keeps the focus after Enter, and its
    // focus is on its text part, which counts as the field.
    if !(view.page_input_draft && focus::is_focused(ui.ctx(), edit.response.id)) {
        view.page_input_draft = false;
        view.page_input = view.current_page_label(labels.get(view.current()).map(String::as_str));
    }

    if fit.position {
        let label = labels.get(current).map_or("", String::as_str);
        // Out of range (an empty document) reads "Page 0 of 0", never past the end.
        let shown = if current < page_count { current + 1 } else { page_count };
        let of = crate::i18n::fmt(crate::i18n::t("Page {p} of {n}"), &[("p", &shown.to_string()), ("n", &page_count.to_string())]);
        Text::new(super::page_position(current, page_count, label)).role(TypeRole::Caption).tooltip(of).show(ui);
    }

    if fit.history {
        IconButton::command(IconId::new("chevron_left"), "view.previous_view").show(ui);
        IconButton::command(IconId::new("chevron_right"), "view.next_view").show(ui);
    }
    IconButton::command(IconId::new("chevron_up"), "view.previous_page").show(ui);
    IconButton::command(IconId::new("chevron_down"), "view.next_page").show(ui);

    let (zoom_rect, _) = ui.allocate_exact_size(field_size, egui::Sense::hover());
    let field = ZoomField::new("Zoom", view.canvas_view(), page_size).scale(ZoomScale::Points).show_at(ui, zoom_rect);
    if let Some(edited) = field.view.committed() {
        view.apply_canvas_view(edited);
    }

    if fit.zoom_buttons {
        IconButton::command(IconId::new("zoom_in"), "view.zoom.in").show(ui);
        IconButton::command(IconId::new("zoom_out"), "view.zoom.out").show(ui);
    }
    if fit.fit {
        IconButton::command(IconId::new("maximize_2"), "view.fit_toggle").show(ui);
    }
    if fit.rotate {
        IconButton::command(IconId::new("rotate_cw"), "view.rotate.cw").show(ui);
    }
    if fit.display {
        // The menu's marks come from the commands' checked state (the catalog), not from here.
        let display_icon = if view.view.display == PageDisplay::Single { "file-text" } else { "columns-2" };
        let display = IconButton::new(IconId::new(display_icon)).label("Page display").popup(PopupKind::Menu).show(ui);
        Menu::new("Page display").opened_by(&display.response, Trigger::Press).show(ui, |ui, _| {
            for command in [
                "view.layout.single",
                "view.layout.two_up",
                "view.continuous",
                "view.page_gaps",
                "view.layout.cover",
                "view.fit_width_scrolling",
                "view.fit_one_page",
                "view.zoom.actual_size",
                "view.zoom.page_level",
                "view.fit_visible",
                "view.read_mode",
                "view.full_screen",
            ] {
                MenuItem::command(command).show(ui);
            }
        });
    }
    if fit.side {
        if rail_on_right {
            IconButton::command(IconId::new("panel_left"), "view.rail.left").show(ui);
        } else {
            IconButton::command(IconId::new("panel_right"), "view.rail.right").show(ui);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One theme's sizes (Comfortable's).
    fn sizes() -> Sizes {
        Sizes { control: 30.0, field: 72.0, gap: 6.0, bar_pad: 8.0, end_gap: 8.0 }
    }

    const EVERYTHING: Fit =
        Fit { view: true, zoom_buttons: true, fit: true, rotate: true, documents: true, history: true, position: true, display: true, side: true };

    /// The controls in the order they join a widening bar, each checked in the fit it is or isn't part of.
    const ORDER: [fn(&Fit) -> bool; 9] =
        [|f| f.view, |f| f.zoom_buttons, |f| f.fit, |f| f.rotate, |f| f.documents, |f| f.history, |f| f.position, |f| f.display, |f| f.side];

    /// The page box, page stepping and the zoom box are the last to go: they are all the narrowest bar shows. As the
    /// bar widens the other controls join one at a time, each waiting for the one before it and keeping everything it
    /// showed, so no control ever gives way to one needed less.
    #[test]
    fn controls_join_one_at_a_time_as_the_bar_widens() {
        let sizes = sizes();
        let mut fits = Vec::new();
        for points in 0..2500 {
            let fit = Fit::in_room(points as f32, &sizes, true, true);
            if fits.last() != Some(&fit) {
                fits.push(fit);
            }
        }
        assert_eq!(fits.first(), Some(&Fit { view: true, ..Fit::default() }), "the narrowest bar shows the page and zoom boxes alone");
        assert_eq!(fits.len(), ORDER.len(), "one control more at each step: {fits:?}");
        for (joined, _) in ORDER.iter().enumerate() {
            // The first `joined + 1` controls are in, the rest are out.
            for (at, control) in ORDER.iter().enumerate() {
                assert_eq!(control(&fits[joined]), at <= joined, "step {joined}, control {at}: {:?}", fits[joined]);
            }
        }
    }

    /// A document that hides the toolbar never gets the document buttons: the view controls join as they do otherwise
    /// and take the room the buttons would have had. Without a document the buttons are all the bar shows, however
    /// wide; without either, nothing.
    #[test]
    fn what_is_not_shown_leaves_its_room_to_the_controls_after_it() {
        let sizes = sizes();
        assert_eq!(Fit::in_room(f32::INFINITY, &sizes, true, false), Fit { documents: false, ..EVERYTHING });
        assert_eq!(Fit::in_room(0.0, &sizes, false, true), Fit::default(), "no document: nothing until the buttons fit");
        assert_eq!(
            Fit::in_room(f32::INFINITY, &sizes, false, true),
            Fit { documents: true, ..Fit::default() },
            "no document: only the document buttons"
        );
        assert_eq!(Fit::in_room(f32::INFINITY, &sizes, false, false), Fit::default());
        // The controls after the buttons come once the buttons fit, with or without them.
        let with = Fit::in_room(f32::INFINITY, &sizes, true, true);
        let without = Fit::in_room(f32::INFINITY, &sizes, true, false);
        assert_eq!((with, without), (EVERYTHING, Fit { documents: false, ..EVERYTHING }));
    }

    /// The bar's parts as the slot narrows: one row while the strip's every tab and the page and zoom boxes fit beside
    /// the menu titles, then the view controls on a row of their own. The view controls always show, and once they
    /// have left the bar's row they never come back to it.
    #[test]
    fn the_view_controls_take_their_own_row_once_the_strip_s_tabs_leave_them_no_room() {
        let sizes = sizes();
        let layouts: Vec<Layout> = (0..2500).map(|points| Layout::of(points as f32, &sizes, true, true, true, true)).collect();
        assert!(layouts.iter().all(|layout| layout.fit.view), "the view controls always show");
        let own_row = |layout: &Layout| layout.own_row;
        let first_shared = layouts.iter().position(|layout| !own_row(layout)).expect("a wide slot shares the row");
        assert!(layouts[..first_shared].iter().all(own_row) && layouts[first_shared..].iter().all(|layout| !own_row(layout)), "the row changes once");
        assert_eq!(layouts.last(), Some(&Layout { fit: EVERYTHING, bar: 2.0 * 8.0 + 228.0 + 8.0 + EVERYTHING.end_width(&sizes), own_row: false }));

        // Their own row has the whole width: just below the width they left the bar's row, it shows more than the
        // bar's row does just above it.
        let (below, above) = (&layouts[first_shared - 1], &layouts[first_shared]);
        assert!(below.fit.end_width(&sizes) > above.fit.end_width(&sizes), "{:?} against {:?}", below.fit, above.fit);
        for (points, layout) in layouts.iter().enumerate() {
            let width = points as f32;
            if layout.own_row {
                // The strip's row leaves the menus room for their button, or folds the strip to its least.
                let menus = width - layout.bar;
                assert!(menus >= sizes.menu_button() || layout.bar <= 2.0 * 8.0 + sizes.strip_least(), "{width}: {}", layout.bar);
            } else {
                // With the menu titles shown, the strip whole and the core fit beside each other.
                let rest = width - sizes.menu_titles() - 2.0 * 8.0 - 8.0 - sizes.strip_whole();
                assert!(rest >= Fit::core(&sizes), "{width}: {rest}");
            }
        }
    }

    /// The menus keep the rest of the slot: on the bar's row the bar asks for no more than the slot leaves beside the
    /// menu titles, so they never fold for it, and the view controls fit what they asked for. A hidden toolbar shows
    /// no strip and no view controls and asks for nothing; no document leaves the document buttons; and with no strip
    /// the row the controls leave is the menus' own, while they keep the bar's row once the menu titles and the page
    /// and zoom boxes fit beside each other.
    #[test]
    fn the_bar_asks_for_what_it_shows_and_the_menus_keep_the_rest() {
        let sizes = sizes();
        let least = crate::MIN_WINDOW_SIZE[0];
        for points in least as usize..2500 {
            let width = points as f32;
            let layout = Layout::of(width, &sizes, true, true, true, true);
            let titled = width - sizes.menu_titles();
            assert!(layout.own_row || layout.bar <= titled, "{width}: {} over {titled}", layout.bar);
            assert!(layout.fit.end_width(&sizes) <= width, "{width}: {:?}", layout.fit);
            assert!(layout.bar <= width && Layout::of(width, &sizes, false, true, true, true).bar <= width, "{width}: the slot holds the bar");
        }
        let at = |width, tools| Layout::of(width, &sizes, true, tools, true, true);
        assert!(at(least, true).own_row, "the least window gives the view controls their own row beside the strip");
        let bare = at(least, false);
        assert!(bare.own_row && bare.bar == 0.0 && bare.fit.view, "no strip, the menus' titles leave no room: the row is the menus' own: {bare:?}");
        let shared = sizes.menu_titles() + 2.0 * 8.0 + 8.0 + Fit::core(&sizes);
        assert!(!at(shared, false).own_row, "no strip: the controls keep the bar's row once the menu titles and the core fit");
        let hidden = Layout::of(1400.0, &sizes, true, false, false, false);
        assert_eq!((hidden.fit, hidden.bar, hidden.own_row), (Fit::default(), 0.0, false), "nothing to show asks for nothing");
        let buttons = Layout::of(1400.0, &sizes, true, false, false, true);
        assert_eq!(buttons.fit, Fit { documents: true, ..Fit::default() }, "no document: the document buttons");
    }
}
