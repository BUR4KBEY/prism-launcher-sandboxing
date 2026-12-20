//! What the window shows. Every colour, size and spacing comes from `theme`.
//! Breakpoints follow DESIGN.md §6 and are decided here, from the window size.

use iced::widget::{
    button, canvas, center, checkbox, column, container, mouse_area, opaque, responsive, row, scrollable, space, stack,
    text, text_input, tooltip,
};
use iced::{Center, Color, Element, Fill, Padding, Shrink, Size, Theme};

use crate::prism::{Blocked, ChangeId, Guard, Installed, Instance, Outcome, Wrap};
use crate::seal::{Logo, Seal};
use crate::theme::{
    self, AMBER, BADGE, CAUTION, ICON, ICON_BADGE, ICON_HEADER, ICON_SMALL, KNOB, LIST_ROW, MINT, MUTED, PILL, RED, S4,
    S8, S12, S16, S24, S32, SEAL, SEAL_SMALL, SMALL_BADGE, SOFT, SWITCH, body, caption, display, heading, icon, mono,
    small, strong, title,
};
use crate::{ALWAYS_SEALED, App, Dialog, Filter, Message, Options, Origin, PERMISSIONS, PRESETS, blocked_text, same};

type Style = fn(&Theme, button::Status) -> button::Style;

#[derive(Clone, Copy, PartialEq)]
enum Mode {
    Wide,
    Medium,
    Narrow,
}

/// An icon that takes the colour of the text beside it.
fn glyph<'a>(glyph: char, size: f32) -> text::Text<'a> {
    text(glyph).font(theme::ICONS).size(size).line_height(1.0)
}

/// A button not on screen yet. `App::place` builds it where it goes, so the
/// keyboard's focus order follows the layout.
pub struct Act {
    symbol: Option<char>,
    label: String,
    style: Style,
    message: Option<Message>,
    small: bool,
}

/// A button: optional 16 icon, then a verb and its object. 36 high. `None`
/// disables it.
fn act(symbol: Option<char>, label: impl Into<String>, style: Style, message: Option<Message>) -> Act {
    Act { symbol, label: label.into(), style, message, small: false }
}

/// 28 high: Back, Undo and actions inside a row.
fn small_act(symbol: Option<char>, label: impl Into<String>, style: Style, message: Option<Message>) -> Act {
    Act { small: true, ..act(symbol, label, style, message) }
}

/// `text` cut to `max` characters with an ellipsis.
fn ellipsize(text: &str, max: usize) -> String {
    match text.char_indices().nth(max.saturating_sub(1)) {
        Some((cut, _)) if text.chars().count() > max => format!("{}…", text[..cut].trim_end()),
        _ => text.to_owned(),
    }
}

/// A path cut in the middle to `max` characters, so both ends stay readable.
fn middle(text: &str, max: usize) -> String {
    let count = text.chars().count();
    if count <= max || max < 3 {
        return text.to_owned();
    }
    let keep = max - 1;
    let head: String = text.chars().take(keep / 2).collect();
    let tail: String = text.chars().skip(count - (keep - keep / 2)).collect();
    format!("{head}…{tail}")
}

/// Characters of proportional text that fit in `width` at `size`.
// shortcut: assumes an average glyph width, so a cut can land a few characters
// early or late; clipping catches the rest. Upgrade when iced can ellipsize.
fn fits(width: f32, size: f32) -> usize {
    (width / (size * 0.58)).max(1.0) as usize
}

fn mono_fits(width: f32) -> usize {
    (width / (theme::SMALL_SIZE * theme::MONO_ADVANCE)).max(1.0) as usize
}

fn tip<'a>(content: impl Into<Element<'a, Message>>, full: String) -> Element<'a, Message> {
    tooltip(content, container(small(full)).padding(S8).style(theme::tooltip), tooltip::Position::Bottom).into()
}

/// A switch, `amount` of the way to on.
fn switch<'a>(amount: f32, enabled: bool) -> Element<'a, Message> {
    let inset = (SWITCH.1 - KNOB) / 2.0;
    let travel = SWITCH.0 - KNOB - 2.0 * inset;
    container(container(space()).width(KNOB).height(KNOB).style(theme::knob(amount, enabled)))
        .width(SWITCH.0)
        .height(SWITCH.1)
        .padding(Padding { top: inset, left: inset + travel * amount, ..Padding::ZERO })
        .style(theme::track(amount, enabled))
        .into()
}

/// Static status: 24 high, tinted, 14 icon and Small Semibold text.
fn pill<'a>(color: Color, symbol: char, label: &'a str) -> Element<'a, Message> {
    container(row![icon(symbol, ICON_SMALL, color), caption(label).color(color)].spacing(S8).align_y(Center))
        .height(PILL)
        .padding([S4, S12])
        .style(theme::pill(color))
        .into()
}

fn badge<'a>(color: Color, symbol: char) -> Element<'a, Message> {
    container(icon(symbol, ICON_BADGE, color)).center(BADGE).style(theme::badge(color)).into()
}

fn small_badge<'a>(color: Color, symbol: char) -> Element<'a, Message> {
    container(icon(symbol, ICON_SMALL, color)).center(SMALL_BADGE).style(theme::small_badge(color)).into()
}

/// A one-line notice inside the page: only the icon takes the state colour.
fn notice<'a>(color: Color, symbol: char, content: String) -> Element<'a, Message> {
    row![icon(symbol, ICON_SMALL, color), small(content).color(SOFT).width(Fill)].spacing(S8).into()
}

/// What the one banner says, by the priority in SPEC.md §6.
struct Banner {
    in_list: bool,
    color: Color,
    symbol: char,
    title: String,
    detail: String,
    buttons: Vec<Act>,
}

impl App {
    /// Builds `act` and makes it reachable from the keyboard.
    fn place(&self, act: Act, fill: bool) -> Element<'_, Message> {
        let mut content = row![].spacing(S8).align_y(Center);
        if let Some(symbol) = act.symbol {
            content = content.push(glyph(symbol, ICON));
        }
        let primary = std::ptr::fn_addr_eq(act.style, theme::primary as Style);
        let focused = self.focusable(&act.message, primary);
        let content = content.push(strong(act.label));
        // A full-width button keeps its label in the middle.
        let content: Element<'_, Message> =
            if fill { container(content).center_x(Fill).into() } else { content.into() };
        button(content)
            .padding(if act.small { [S4, S12] } else { [S8, S16] })
            .style(theme::ring(act.style, focused))
            .on_press_maybe(act.message)
            .width(if fill { Fill } else { Shrink })
            .into()
    }

    /// Registers a control for Tab, Enter and Space, in layout order, and says
    /// whether it has keyboard focus. Disabled controls (`None`) are skipped.
    fn focusable(&self, message: &Option<Message>, primary: bool) -> bool {
        let Some(message) = message else {
            return false;
        };
        self.targets.borrow_mut().push((message.clone(), primary));
        self.focus.as_ref().is_some_and(|focus| same(message, focus))
    }

    /// Text and buttons side by side when `width` allows, else buttons under the text.
    fn banner_view(&self, banner: Banner, width: f32) -> Element<'_, Message> {
        let text = column![heading(banner.title), small(banner.detail).color(SOFT)].spacing(S4).width(Fill);
        let wide = width >= theme::BANNER_SPLIT;
        let buttons = banner.buttons.into_iter().map(|act| self.place(act, !wide));
        let content: Element<'_, Message> = if wide {
            row![badge(banner.color, banner.symbol), text, row(buttons).spacing(S8).align_y(Center)]
                .spacing(S16)
                .align_y(Center)
                .into()
        } else {
            column![row![badge(banner.color, banner.symbol), text].spacing(S12), column(buttons).spacing(S8)]
                .spacing(S12)
                .into()
        };
        container(content).padding(S16).width(Fill).style(theme::banner(banner.color)).into()
    }

    /// A segmented control. Each item: label, count, selected, message.
    /// Stacked when `stacked`, one row otherwise.
    fn segmented<'a>(
        &'a self,
        items: Vec<(&'a str, Option<usize>, bool, Option<Message>)>,
        stacked: bool,
    ) -> Element<'a, Message> {
        let segments: Vec<Element<'a, Message>> = items
            .into_iter()
            .map(|(label, count, selected, message)| {
                let mut content = row![strong(label).wrapping(text::Wrapping::None)].spacing(S8).align_y(Center);
                if let Some(count) = count {
                    content = content.push(mono(count.to_string()).color(MUTED));
                }
                // Room in proportion to the label, so a long one isn't cut while short ones idle.
                let width = if stacked { Fill } else { iced::Length::FillPortion(label.len() as u16 + 4) };
                let focused = self.focusable(&message, false);
                button(container(content).center_x(Fill))
                    .on_press_maybe(message)
                    .width(width)
                    .padding([S4, S4])
                    .style(theme::ring(theme::segment(selected), focused))
                    .into()
            })
            .collect();
        let segments: Element<'a, Message> = if stacked { column(segments).into() } else { row(segments).into() };
        container(segments).padding(1).style(theme::segments).into()
    }

    fn tilde(&self, path: &std::path::Path) -> String {
        match path.strip_prefix(&self.home) {
            Ok(rest) => format!("~/{}", rest.display()),
            Err(_) => path.display().to_string(),
        }
    }

    /// Messages name files by full path. On screen the home folder is `~`.
    fn short(&self, message: &str) -> String {
        message.replace(&*self.home.to_string_lossy(), "~")
    }

    pub fn view(&self) -> Element<'_, Message> {
        responsive(move |size| self.frame(size)).into()
    }

    fn frame(&self, size: Size) -> Element<'_, Message> {
        // Layout can run more than once per frame; the last run is what's on screen.
        self.targets.borrow_mut().clear();
        let mode = match size.width {
            width if width >= theme::WIDE => Mode::Wide,
            width if width >= theme::MEDIUM => Mode::Medium,
            _ => Mode::Narrow,
        };
        let banner = self.banner();
        let fine = banner.is_none();
        let (status, error) = match banner {
            Some(banner) if banner.in_list && !self.prism.instances.is_empty() => (Some(banner), None),
            other => (None, other),
        };
        let base: Element<'_, Message> = match mode {
            Mode::Narrow if self.page_open || self.prism.instances.is_empty() => self.content(size.width, mode, error),
            Mode::Narrow => self.list(size.width, mode, status.or(error), fine),
            Mode::Wide | Mode::Medium => {
                let list = if mode == Mode::Wide { theme::LIST_WIDE } else { theme::LIST_MEDIUM };
                row![
                    self.list(list, mode, status, fine),
                    container(space()).width(1).height(Fill).style(theme::rule),
                    self.content(size.width - list - 1.0, mode, error)
                ]
                .into()
            }
        };
        let base = container(base).width(Fill).height(Fill).style(theme::window);
        match &self.dialog {
            Some(dialog) => {
                // Focus stays inside the dialog.
                self.targets.borrow_mut().clear();
                let scrim = center(opaque(self.dialog(dialog, size))).style(theme::scrim);
                stack![base, opaque(mouse_area(scrim).on_press(Message::CloseDialog))].into()
            }
            None => base.into(),
        }
    }

    fn pad(mode: Mode) -> f32 {
        if mode == Mode::Wide { S24 } else { S16 }
    }

    fn zoom_controls(&self) -> Element<'_, Message> {
        let control = |label: String, step, hint: &str| {
            let button = small_act(None, label, theme::secondary, Some(Message::Zoom(step)));
            tip(self.place(button, false), hint.to_owned())
        };
        row![
            caption("Zoom").color(MUTED),
            space::horizontal(),
            control("−".into(), -1, "Zoom out (Ctrl+−)"),
            control(format!("{}0%", self.zoom), 0, "Reset zoom (Ctrl+0)"),
            control("+".into(), 1, "Zoom in (Ctrl++)"),
        ]
        .spacing(S4)
        .align_y(Center)
        .into()
    }

    /// The instance list pane, `width` wide.
    fn list(&self, width: f32, mode: Mode, status: Option<Banner>, fine: bool) -> Element<'_, Message> {
        let inner = width - 2.0 * S16;
        let instances = &self.prism.instances;
        let (summary, banner) = if mode == Mode::Narrow { (None, status) } else { (status, None) };
        let mut actions = Vec::new();
        let tagline: Element<'_, Message> = if let Some(summary) = summary {
            actions = summary.buttons;
            let line = row![icon(summary.symbol, ICON_SMALL, summary.color), small(summary.title).color(summary.color)];
            tip(line.spacing(S8), summary.detail)
        } else if fine && !instances.is_empty() {
            let line = match instances.len() {
                1 => "Sandboxed".to_owned(),
                total => format!("All {total} sandboxed"),
            };
            row![icon(theme::SHIELD_CHECK, ICON_SMALL, MINT), small(line).color(MINT)].spacing(S8).into()
        } else {
            small("Sealed unless you open it").color(MUTED).into()
        };
        let brand = row![canvas(Logo).width(BADGE).height(BADGE), column![title("Prism Sandbox"), tagline].spacing(S4)]
            .spacing(S12)
            .align_y(Center);
        let mut pane = column![brand].spacing(S16);
        if let Some(banner) = banner {
            pane = pane.push(self.banner_view(banner, inner));
        }
        if instances.is_empty() {
            return container(pane.push(self.zoom_controls()))
                .width(width)
                .height(Fill)
                .padding(S16)
                .style(theme::list_pane)
                .into();
        }

        let search = text_input("Search instances", &self.search)
            .id(crate::SEARCH)
            .on_input(Message::Search)
            .icon(theme::search_icon())
            .padding([S8, S12])
            .size(theme::BODY_SIZE)
            .style(theme::input);
        // A clear button inside the box while it has text.
        let search: Element<'_, Message> = if self.search.is_empty() {
            search.into()
        } else {
            let clear =
                button(glyph(theme::CLOSE, ICON)).on_press(Message::ClearSearch).padding(S4).style(theme::quiet);
            stack![search, container(clear).align_right(Fill).center_y(Fill).padding([0.0, S8])].into()
        };

        let is_open = |instance: &&Instance| self.granted(instance) != Options::default();
        let is_exposed = |instance: &&Instance| matches!(instance.guard, Guard::Exposed(_));
        // The search box draws its own focus.
        self.focusable(&Some(Message::FocusSearch), false);
        let filters = self.segmented(
            [
                (Filter::All, "All", instances.len()),
                (Filter::Open, "Open", instances.iter().filter(is_open).count()),
                (Filter::Exposed, "Not sandboxed", instances.iter().filter(is_exposed).count()),
            ]
            .into_iter()
            .map(|(filter, label, count)| (label, Some(count), self.filter == filter, Some(Message::Filter(filter))))
            .collect(),
            inner < theme::LIST_WIDE - 2.0 * S16,
        );

        let visible = self.visible();
        let mut list = column![].spacing(S4);
        for instance in &visible {
            let granted = self.granted(instance);
            // A broken settings file stops every launch, so it outranks the sandbox state.
            let sandboxed = matches!(instance.guard, Guard::Global | Guard::Own) && self.locked.is_none();
            let open: Vec<_> =
                PERMISSIONS.iter().zip(granted.flags()).filter(|(_, on)| *on).map(|(p, _)| p.short).collect();
            let (status, color) = match (sandboxed, open.is_empty()) {
                (false, _) if self.locked.is_some() => ("Won't start".to_owned(), RED),
                (false, _) if matches!(instance.guard, Guard::Unreadable(_)) => ("Can't be read".to_owned(), RED),
                (false, _) => ("Not sandboxed".to_owned(), RED),
                (true, true) => ("Sealed".to_owned(), MINT),
                (true, false) => (format!("{} open", open.join(" + ")), AMBER),
            };
            let selected = mode != Mode::Narrow && self.selected.as_ref() == Some(&instance.folder);
            // Something to fix: not sandboxed, or a change to Prism waits for it.
            let pending = self.plan.changes.iter().any(|change| change.id.folder() == Some(&instance.folder));
            let marker = match (sandboxed, pending) {
                (false, _) => Some((RED, theme::SHIELD_OFF)),
                (true, true) => Some((AMBER, CAUTION)),
                (true, false) => None,
            };
            let marker_width = if marker.is_some() { SMALL_BADGE + S12 } else { 0.0 };
            let text_width = inner - 2.0 * S12 - SEAL_SMALL - S12 - marker_width;
            let mut content = row![
                canvas(Seal::small(granted.flags().map(f32::from), sandboxed)).width(SEAL_SMALL).height(SEAL_SMALL),
                column![
                    strong(ellipsize(&instance.name, fits(text_width, theme::BODY_SIZE)))
                        .wrapping(text::Wrapping::None),
                    small(ellipsize(&status, fits(text_width, theme::SMALL_SIZE)))
                        .color(color)
                        .wrapping(text::Wrapping::None)
                ]
                .spacing(S4)
                .clip(true)
                .width(Fill),
            ]
            .spacing(S12)
            .align_y(Center);
            if let Some((color, symbol)) = marker {
                content = content.push(small_badge(color, symbol));
            }
            let select = Some(Message::Select(instance.folder.clone()));
            let focused = self.focusable(&select, false);
            let row = button(container(content).height(Fill).align_y(Center))
                .on_press_maybe(select)
                .width(Fill)
                .height(LIST_ROW)
                .padding([0.0, S12])
                .style(theme::ring(theme::list_row(selected), focused));
            list = list.push(tip(row, instance.name.clone()));
        }
        if visible.is_empty() {
            let clear =
                self.place(small_act(None, "Clear search and filter", theme::quiet, Some(Message::ClearSearch)), false);
            list = list.push(column![small("Nothing matches.").color(MUTED), clear].spacing(S8).padding([S12, S12]));
        }

        let pane = pane.push(search).push(filters);
        let scroll = |items| scrollable(items).direction(theme::scrollbar()).style(theme::scroll).height(Fill);
        let mut pane = if mode == Mode::Narrow {
            // A stacked banner and filters can otherwise crowd every instance off screen.
            column![scroll(pane.push(list))]
        } else {
            pane.push(scroll(list))
        };
        for action in actions {
            pane = pane.push(self.place(Act { style: theme::secondary, ..action }, true));
        }
        let pane = pane.push(self.zoom_controls()).spacing(S16);
        container(pane).width(width).height(Fill).padding(S16).style(theme::list_pane).into()
    }

    /// Only blocking errors belong above the selected instance.
    fn content(&self, width: f32, mode: Mode, banner: Option<Banner>) -> Element<'_, Message> {
        let pad = Self::pad(mode);
        let inner = (width - 2.0 * pad).min(theme::CONTENT_MAX);
        let mut pinned = column![].spacing(S16).max_width(theme::CONTENT_MAX);
        let back = mode == Mode::Narrow && !self.prism.instances.is_empty();
        if back {
            pinned =
                pinned.push(self.place(small_act(Some(theme::BACK), "Back", theme::quiet, Some(Message::Back)), false));
        }
        let has_pinned = back || banner.is_some();
        if let Some(banner) = banner {
            pinned = pinned.push(self.banner_view(banner, inner));
        }
        let pinned = container(pinned).padding(if has_pinned {
            Padding { bottom: S16, ..Padding::new(pad) }
        } else {
            Padding::ZERO
        });
        let page = match self.selected() {
            Some(instance) => self.page(instance, inner),
            None => return column![pinned, self.empty()].into(),
        };
        let page = container(container(page).max_width(theme::CONTENT_MAX))
            .padding(Padding { top: if has_pinned { 0.0 } else { pad }, ..Padding::new(pad) });
        let mut pane = column![
            pinned.height(Shrink),
            scrollable(page).direction(theme::scrollbar()).style(theme::scroll).height(Fill)
        ];
        if let Some(bar) = &self.change_bar {
            let mut line = row![icon(theme::CHECK, ICON_SMALL, MINT), small(&bar.text).color(SOFT).width(Fill)]
                .spacing(S8)
                .align_y(Center);
            if bar.undo.is_some() {
                line =
                    line.push(self.place(
                        small_act(Some(theme::UNDO), "Undo", theme::quiet, Some(Message::UndoPermission)),
                        false,
                    ));
            }
            pane = pane.push(
                container(container(line).max_width(theme::CONTENT_MAX)).padding([S8, pad]).style(theme::change_bar),
            );
        }
        pane.into()
    }

    /// "Review 3 changes…", or the reason it can't be pressed.
    fn review_button(&self, label: String, origin: Origin, style: Style) -> Act {
        act(None, label, style, (!matches!(self.blocked, Some(Blocked::Path(_)))).then_some(Message::Review(origin)))
    }

    /// The sentence under a disabled Prism button.
    fn blocked_reason(&self) -> Option<String> {
        self.blocked.as_ref().map(|blocked| self.short(&blocked_text(blocked)))
    }

    /// The one banner, by priority. None when everything is fine.
    fn banner(&self) -> Option<Banner> {
        let prism = &self.prism;
        let (total, exposed) = (prism.instances.len(), prism.exposed());
        let wrapper = self.tilde(&prism.wrapper);
        let count = self.plan.all().len();
        let review = || {
            if count == 0 {
                return vec![];
            }
            let label = format!("Review {count} change{}…", if count == 1 { "" } else { "s" });
            vec![self.review_button(label, Origin::All, theme::primary)]
        };
        // Review is read-only. Only confirmation needs Prism closed.
        let then = |detail: &str| match self.blocked_reason() {
            Some(reason) => format!("{detail} {reason}"),
            None => detail.to_owned(),
        };
        let banner = |color, symbol, title: String, detail: String, buttons| {
            Some(Banner { in_list: false, color, symbol, title, detail, buttons })
        };
        let status = |color, symbol, title: String, detail: String, buttons| {
            Some(Banner { in_list: true, color, symbol, title, detail, buttons })
        };
        let default_pending = self.plan.get(&ChangeId::Default).is_some() && !matches!(prism.global, Wrap::Sandbox(_));
        if let Some(error) = &prism.error {
            banner(RED, CAUTION, "Prism's files can't be read".to_owned(), self.short(error), vec![])
        } else if let Some(problem) = &self.locked {
            banner(
                RED,
                theme::BROKEN_FILE,
                "The settings file is broken, so no instance will start".to_owned(),
                format!(
                    "{}. Fix it by hand (this window checks again when you come back), or reset it.",
                    self.short(problem)
                ),
                vec![
                    act(None, "Reset settings file…", theme::danger, Some(Message::AskReset)),
                    act(Some(theme::COPY), "Copy path", theme::quiet, Some(Message::CopyPath)),
                ],
            )
        } else if let Some(failure) = &self.failure {
            banner(
                RED,
                CAUTION,
                "Your change wasn't saved".to_owned(),
                format!(
                    "{} The switches show what the settings file still says. Fix the problem, then try again.",
                    self.short(&failure.error)
                ),
                vec![act(None, "Try again", theme::secondary, Some(Message::Retry))],
            )
        } else if let Some(Blocked::Path(why)) = &self.blocked {
            let title = "This home folder's path can't go into Prism's settings".to_owned();
            banner(RED, CAUTION, title, self.short(why), vec![])
        } else if !prism.configured && (exposed > 0 || total == 0) {
            let detail = "Start Prism Launcher once and close it. This window checks again when you come back.";
            banner(
                RED,
                theme::SHIELD_OFF,
                "Prism Launcher hasn't saved its settings yet".to_owned(),
                detail.to_owned(),
                vec![],
            )
        } else if exposed == 0
            && let Some(instance) = prism.instances.iter().find(|i| matches!(i.guard, Guard::Unreadable(_)))
        {
            let title = "Can't verify sandboxing".to_owned();
            let detail = format!(
                "Can't read {}. Check its file permissions, then return to this window.",
                self.tilde(
                    &self.home.join(".local/share/PrismLauncher/instances").join(&instance.folder).join("instance.cfg")
                )
            );
            status(RED, CAUTION, title, detail, review())
        } else if total == 0 && default_pending {
            let detail = then("Mods in its instances can reach everything you can. Review the changes that fix it.");
            banner(RED, theme::SHIELD_OFF, "Prism isn't using the sandbox yet".to_owned(), detail, review())
        } else if exposed > 0 {
            let title = format!("{exposed} of {total} not sandboxed");
            let detail = then("Mods in these instances can reach everything you can.");
            status(RED, theme::SHIELD_OFF, title, detail, review())
        } else if prism.installed != Installed::Current {
            let (title, detail, label) = if prism.installed == Installed::Missing {
                (
                    "Sandbox script missing",
                    format!("No instance will start until it is installed at {wrapper}."),
                    "Install the sandbox…",
                )
            } else {
                (
                    "Sandbox out of date",
                    format!("{wrapper} differs from this app's version. Updating it changes no setting."),
                    "Update the sandbox…",
                )
            };
            let buttons = vec![self.review_button(label.to_owned(), Origin::Script, theme::primary)];
            status(AMBER, CAUTION, title.to_owned(), then(&detail), buttons)
        } else if count > 0 {
            let detail = then(
                "Move them into the app, so the switches show everything that is open and you can change it here.",
            );
            status(AMBER, CAUTION, "Command flags active".to_owned(), detail, review())
        } else {
            None
        }
    }

    /// What a page shows instead of switches when they would not mean anything.
    fn blocked<'a>(&'a self, instance: &'a Instance) -> Element<'a, Message> {
        let (title, text) = match (&self.locked, &instance.guard) {
            (Some(_), _) => (
                "Won't start",
                "The settings file is broken, so the sandbox refuses to launch any instance. Fix the file to see and change what this instance may do.".to_owned(),
            ),
            (None, Guard::Unreadable(why)) => (
                "Can't be read",
                format!("{} Prism may still launch it, without the sandbox. Check the file's permissions.", self.short(why)),
            ),
            (None, Guard::Exposed(why)) => (
                "Not sandboxed",
                format!("{why} A mod in this instance can reach everything you can: your home folder, SSH keys and browser profiles."),
            ),
            (None, _) => unreachable!("only called for a locked file or an exposed instance"),
        };
        let mut card = column![
            row![badge(RED, theme::SHIELD_OFF), heading(title)].spacing(S12).align_y(Center),
            body(text).color(SOFT),
        ]
        .spacing(S12);
        if self.locked.is_none() {
            let settings = self.settings(&instance.folder).flags();
            let stored: Vec<_> = PERMISSIONS
                .iter()
                .zip(settings)
                .map(|(p, on)| format!("{} {}", p.short, if on { "open" } else { "sealed" }))
                .collect();
            card = card.push(small(format!("Once sandboxed: {}.", stored.join(", "))).color(SOFT));
            if !self.plan.for_instance(&instance.folder).is_empty() && self.prism.configured {
                let origin = Origin::Instance(instance.folder.clone());
                let button = self.review_button("Sandbox this instance…".to_owned(), origin, theme::secondary);
                card = card.push(self.place(button, false));
                if let Some(reason) = self.blocked_reason() {
                    card = card.push(notice(MUTED, theme::LOCK, reason));
                }
            }
        }
        container(card).padding(S16).width(Fill).style(theme::card).into()
    }

    /// An instance's page, laid out for a content pane `width` wide.
    fn page<'a>(&'a self, instance: &'a Instance, width: f32) -> Element<'a, Message> {
        let granted = self.granted(instance);
        let locked = self.locked.is_some();
        let amounts = self.switches.each_ref().map(|switch| switch.interpolate(0.0, 1.0, self.now));
        let open = granted.flags().into_iter().filter(|on| *on).count();
        let sandboxed = !locked && matches!(instance.guard, Guard::Global | Guard::Own);

        let (color, symbol, status) = match &instance.guard {
            _ if locked => (RED, theme::SHIELD_OFF, "Won't start"),
            Guard::Global | Guard::Own => (MINT, theme::SHIELD_CHECK, "Sandboxed"),
            Guard::Exposed(_) => (RED, theme::SHIELD_OFF, "Not sandboxed"),
            Guard::Unreadable(_) => (RED, CAUTION, "Can't be read"),
        };
        let meta =
            if instance.meta.is_empty() { "Minecraft version unknown".to_owned() } else { instance.meta.clone() };
        // Two lines of the name at most, then an ellipsis.
        let name_width = width - SEAL - S16;
        let name = ellipsize(&instance.name, fits(name_width, theme::DISPLAY_SIZE) * 2 - 6);
        let lines = 2.0 * theme::DISPLAY_SIZE * theme::DISPLAY_LINE;
        let name = container(display(name)).max_height(lines + 1.0).clip(true);
        let mut heading_column =
            column![tip(name, instance.name.clone()), small(meta).color(MUTED), pill(color, symbol, status)]
                .spacing(S8)
                .width(Fill);
        if sandboxed {
            // One sentence to check against what the user meant to allow.
            let phrases = |wanted: bool, last: &str| {
                let all = PERMISSIONS.iter().zip(granted.flags()).filter(|(_, on)| *on == wanted);
                let all: Vec<_> = all.map(|(p, _)| if wanted { p.can } else { p.cannot }).collect();
                match all.split_last() {
                    Some((end, [])) => end.to_string(),
                    Some((end, start)) => format!("{} {last} {end}", start.join(", ")),
                    None => String::new(),
                }
            };
            let verdict = match open {
                0 => format!("Mods here can't {}. Nothing they write survives exit.", phrases(false, "or")),
                3 => format!("Mods here can {}.", phrases(true, "and")),
                _ => format!("Mods here can {}. They can't {}.", phrases(true, "and"), phrases(false, "or")),
            };
            heading_column = heading_column.push(body(verdict).color(SOFT));
            let disable = self.review_button(
                "Disable sandboxing…".into(),
                Origin::Disable(instance.folder.clone()),
                theme::danger,
            );
            heading_column = heading_column.push(self.place(disable, false));
        }
        let seal = canvas(Seal::small(amounts, sandboxed)).width(SEAL).height(SEAL);
        let header = row![seal, heading_column].spacing(S16);

        let mut page = column![header].spacing(S24);
        let mut notices = Vec::new();
        if let Some(message) = &self.notice {
            notices.push(notice(AMBER, CAUTION, self.short(message)));
        }
        if let Some(last) = &self.last {
            let text = match (last.undone, last.changed()) {
                (true, _) => "Last change to Prism: undone.".to_owned(),
                (false, 1) => "Last change to Prism: 1 file changed.".to_owned(),
                (false, files) => format!("Last change to Prism: {files} files changed."),
            };
            notices.push(
                row![
                    icon(theme::INFO, ICON_SMALL, MUTED),
                    small(text).color(SOFT).width(Fill),
                    self.place(small_act(None, "Show", theme::quiet, Some(Message::ShowLast)), false)
                ]
                .spacing(S8)
                .align_y(Center)
                .into(),
            );
        }
        if sandboxed && instance.flags != Options::default() {
            let open: Vec<_> =
                PERMISSIONS.iter().zip(instance.flags.flags()).filter(|(_, on)| *on).map(|(p, _)| p.short).collect();
            let text =
                format!("{} keeps {} open, whatever you choose here.", Self::whose(instance), open.join(" and "));
            let mut line =
                row![icon(CAUTION, ICON_SMALL, AMBER), small(text).color(SOFT).width(Fill)].spacing(S8).align_y(Center);
            if !self.plan.changes.is_empty() {
                let origin = if instance.own { Origin::Instance(instance.folder.clone()) } else { Origin::All };
                let message = Some(Message::Review(origin));
                line = line.push(self.place(small_act(None, "Move into the app…", theme::quiet, message), false));
            }
            notices.push(line.into());
        }
        if sandboxed && let Some(reason) = self.blocked_reason() {
            notices.push(notice(MUTED, theme::LOCK, reason));
        }
        if instance.hooks {
            notices.push(notice(
                AMBER,
                CAUTION,
                "It also runs its own pre-launch or post-exit command, outside the sandbox. Check it in Prism under Edit > Settings > Custom commands.".to_owned(),
            ));
        }
        if !notices.is_empty() {
            page = page.push(column(notices).spacing(S8));
        }
        if !sandboxed {
            return page.push(self.blocked(instance)).push(self.details(instance, width)).into();
        }

        let presets = self.segmented(
            PRESETS
                .iter()
                .map(|(name, options)| (*name, None, granted == *options, Some(Message::Preset(*options))))
                .collect(),
            width < theme::PRESETS_SPLIT,
        );

        let rows = column((0..3).map(|index| self.permission(instance, index, amounts[index], width))).spacing(S8);

        let always = row![
            icon(theme::LOCK, ICON_SMALL, MINT),
            small(format!("Always sealed: {}", ALWAYS_SEALED.join(" · "))).color(SOFT).width(Fill)
        ]
        .spacing(S8);

        page.push(column![caption("Start from a preset").color(MUTED), presets].spacing(S8))
            .push(column![caption("Or open one thing at a time").color(MUTED), rows].spacing(S8))
            .push(always)
            .push(self.details(instance, width))
            .into()
    }

    /// One permission: badge, name, state, what it does now, the risk, switch.
    fn permission<'a>(&'a self, instance: &'a Instance, index: usize, amount: f32, width: f32) -> Element<'a, Message> {
        let permission = &PERMISSIONS[index];
        let (on, forced) = (self.granted(instance).flags()[index], instance.flags.flags()[index]);
        let state_color = if on { AMBER } else { MINT };
        let (state, now) = if on { ("Open", permission.open) } else { ("Sealed", permission.sealed) };
        let risk = format!("{} {}", if on { "A mod can" } else { "Once open, a mod can" }, permission.risk);
        let mut words = column![
            row![heading(permission.title), caption(state).color(state_color)].spacing(S8).align_y(Center),
            body(now).color(SOFT),
            row![icon(CAUTION, ICON_SMALL, if on { AMBER } else { MUTED }), small(risk).color(SOFT).width(Fill)]
                .spacing(S8),
        ]
        .spacing(S4)
        .width(Fill);
        if forced {
            words = words.push(
                row![
                    icon(theme::LOCK, ICON_SMALL, MUTED),
                    small(format!(
                        "Kept open by {}. Move it into the app to change it here.",
                        Self::whose(instance).to_lowercase()
                    ))
                    .color(SOFT)
                    .width(Fill)
                ]
                .spacing(S8),
            );
        }
        let badge = badge(if forced { state_color.scale_alpha(theme::DIM) } else { state_color }, permission.glyph);
        let switch = switch(amount, !forced);
        // A text block is never narrower than 160: below that the row becomes a column.
        let content: Element<'a, Message> = if width - 2.0 * S16 - BADGE - SWITCH.0 - 2.0 * S16 >= theme::TEXT_MIN {
            row![badge, words, switch].spacing(S16).align_y(Center).into()
        } else {
            column![row![badge, space::horizontal(), switch].align_y(Center), words].spacing(S12).into()
        };
        let message = (!forced).then_some(Message::Toggle(index));
        let focused = self.focusable(&message, false);
        button(content)
            .on_press_maybe(message)
            .width(Fill)
            .padding(S16)
            .style(theme::ring(theme::permission_row, focused))
            .into()
    }

    fn whose(instance: &Instance) -> &'static str {
        if instance.own { "This instance's own command" } else { "Prism's default command" }
    }

    /// Paths and the instance's command, in mono, cut in the middle to fit.
    fn details<'a>(&'a self, instance: &'a Instance, width: f32) -> Element<'a, Message> {
        let command = match &instance.guard {
            Guard::Own => "This instance's own command, which runs the sandbox".to_owned(),
            Guard::Global => "Prism's default command, which runs the sandbox".to_owned(),
            Guard::Exposed(why) | Guard::Unreadable(why) => why.clone(),
        };
        let label_width = theme::DETAIL_LABEL;
        let line = |label: &'a str, value: String| -> Element<'a, Message> {
            let shown = middle(&value, mono_fits(width - label_width - S16));
            row![small(label).color(MUTED).width(label_width), tip(mono(shown).color(SOFT), value)].into()
        };
        let details = column![
            caption("Details").color(MUTED),
            line("Settings file", self.tilde(&self.config_path)),
            line("Sandbox script", self.tilde(&self.prism.wrapper)),
            line("Folder", format!("instances/{}", instance.folder)),
            row![small("Command").color(MUTED).width(label_width), small(command).color(SOFT).width(Fill)],
        ]
        .spacing(S4);
        let unused = self.unused().len();
        if unused == 0 || self.locked.is_some() {
            return details.into();
        }
        let text = match unused {
            1 => "1 entry in the settings file is for a folder that no longer exists.".to_owned(),
            n => format!("{n} entries in the settings file are for folders that no longer exist."),
        };
        details
            .push(
                row![
                    small(text).color(SOFT).width(Fill),
                    self.place(
                        small_act(None, "Remove unused entries…", theme::danger, Some(Message::AskRemoveUnused)),
                        false
                    )
                ]
                .spacing(S8)
                .align_y(Center),
            )
            .into()
    }

    fn empty(&self) -> Element<'_, Message> {
        let folder = self.tilde(&self.home.join(".local/share/PrismLauncher/instances"));
        center(
            column![
                icon(theme::SHIELD, ICON_HEADER, MUTED),
                display("No instances yet"),
                body(format!(
                    "Prism Sandbox looks for them in {folder}. Create one in Prism Launcher and come back: this window refreshes when you return to it."
                ))
                .color(SOFT)
                .center(),
            ]
            .spacing(S16)
            .align_x(Center)
            .max_width(theme::DIALOG_MAX),
        )
        .padding(S16)
        .into()
    }

    /// A dialog frame: pinned header and buttons, a body that scrolls, sized to the window.
    fn frame_dialog<'a>(
        &'a self,
        color: Color,
        symbol: char,
        heading_text: String,
        content: Element<'a, Message>,
        buttons: Vec<Act>,
        window: Size,
    ) -> Element<'a, Message> {
        let width = theme::DIALOG_MAX.min(window.width - 2.0 * S16);
        let height = window.height - 2.0 * S16;
        let header =
            row![icon(symbol, ICON_HEADER, color), title(heading_text).width(Fill)].spacing(S12).align_y(Center);
        let narrow = width - 2.0 * S24 < 2.0 * theme::TEXT_MIN;
        let buttons: Element<'a, Message> = if narrow {
            // Primary on top when stacked; focus order still follows the list.
            let placed: Vec<_> = buttons.into_iter().map(|act| self.place(act, true)).collect();
            column(placed.into_iter().rev()).spacing(S8).into()
        } else {
            row![space::horizontal()].extend(buttons.into_iter().map(|act| self.place(act, false))).spacing(S8).into()
        };
        // Header, buttons and padding are pinned; the body gets what is left.
        let pinned =
            2.0 * S24 + 2.0 * ICON_HEADER + 2.0 * S16 + if narrow { 2.0 * theme::BUTTON + S8 } else { theme::BUTTON };
        let content = container(scrollable(content).direction(theme::scrollbar()).style(theme::scroll))
            .max_height((height - pinned).max(theme::BUTTON));
        container(column![header, content, buttons].spacing(S16))
            .width(width)
            .max_height(height)
            .padding(S24)
            .style(theme::dialog(color))
            .into()
    }

    fn dialog<'a>(&'a self, dialog: &'a Dialog, window: Size) -> Element<'a, Message> {
        match dialog {
            Dialog::Review { plan, ticked, error } => self.review_dialog(plan, ticked, error, window),
            Dialog::Result { error } => self.result_dialog(error.as_deref(), window),
            Dialog::Reset => self.frame_dialog(
                RED,
                CAUTION,
                "Reset the settings file?".to_owned(),
                body(format!(
                    "Every instance becomes sealed: offline, silent, nothing kept. Worlds that persist today become disposable at their next launch. The broken file is kept beside the new one as {}.broken-<date>, so you can copy choices back by hand.",
                    self.tilde(&self.config_path)
                ))
                .color(theme::SOFT)
                .into(),
                vec![
                    act(None, "Cancel", theme::secondary, Some(Message::CloseDialog)),
                    act(None, "Reset settings file", theme::danger, Some(Message::Reset)),
                ],
                window,
            ),
            Dialog::RemoveUnused => {
                let unused = self.unused();
                self.frame_dialog(
                    AMBER,
                    CAUTION,
                    "Remove unused entries?".to_owned(),
                    column![
                        body(format!(
                            "The settings file has {} entries for instance folders that no longer exist: {}.",
                            unused.len(),
                            unused.join(", ")
                        ))
                        .color(SOFT),
                        small("If one of them was renamed, its permissions are lost: the renamed instance starts sealed.")
                            .color(SOFT),
                    ]
                    .spacing(S8)
                    .into(),
                    vec![
                        act(None, "Cancel", theme::secondary, Some(Message::CloseDialog)),
                        act(None, "Remove unused entries", theme::danger, Some(Message::RemoveUnused)),
                    ],
                    window,
                )
            }
        }
    }

    /// Step 2 of SPEC.md §4.2: every pending change with a checkbox.
    fn review_dialog<'a>(
        &'a self,
        plan: &'a crate::prism::Plan,
        ticked: &'a [ChangeId],
        error: &'a Option<String>,
        window: Size,
    ) -> Element<'a, Message> {
        let width = theme::DIALOG_MAX.min(window.width - 2.0 * S16) - 2.0 * S24;
        let mut list = column![
            small("Nothing is written until you confirm. Each Prism file gets a one-time backup beside it.")
                .color(SOFT)
        ]
        .spacing(S16);
        if let Some(error) = error {
            list = list.push(notice(RED, theme::FAILED, self.short(error)));
        }
        let disabling = matches!(ticked, [ChangeId::Disable(_)]);
        for change in &plan.changes {
            let on = ticked.contains(&change.id);
            let locked = plan.locked(&change.id, ticked);
            let tick: Element<'_, Message> = if disabling {
                strong(&change.title).into()
            } else {
                let id = change.id.clone();
                let focused = self.focusable(&(!locked).then(|| Message::Pick(change.id.clone(), !on)), false);
                checkbox(on)
                    .label(change.title.as_str())
                    .on_toggle_maybe((!locked).then_some(move |on| Message::Pick(id.clone(), on)))
                    .text_size(theme::BODY_SIZE)
                    .spacing(S12)
                    .style(theme::tick(focused))
                    .width(Fill)
                    .into()
            };
            let file = self.tilde(&change.file);
            let mut facts =
                column![tip(mono(middle(&file, mono_fits(width - S32 - S16))).color(MUTED), file)].spacing(S4);
            if change.id != ChangeId::Script {
                let from_to = format!("{} → {}", self.short(&change.old), self.short(&change.new));
                facts = facts.push(mono(from_to).color(SOFT));
            } else {
                facts = facts.push(small(format!("Now {}; after: {}.", change.old, change.new)).color(SOFT));
            }
            if !change.effect.is_empty() {
                facts = facts.push(small(&change.effect).color(SOFT));
            }
            if !change.affects.is_empty() {
                let names = change.affects.join(", ");
                facts = facts.push(small(format!("Reaches {} instances: {names}.", change.affects.len())).color(SOFT));
            }
            for (key, value) in &change.copied {
                facts = facts.push(mono(format!("{key}={value}")).color(SOFT));
            }
            if locked {
                facts = facts.push(notice(MUTED, theme::LOCK, "Needed by the commands you ticked.".to_owned()));
            }
            let left = if disabling { 0.0 } else { S32 };
            list = list.push(column![tick, container(facts).padding(Padding { left, ..Padding::ZERO })].spacing(S4));
        }
        let count = ticked.len();
        let label = format!("Make {count} change{}", if count == 1 { "" } else { "s" });
        let ready = count > 0 && self.blocked.is_none();
        if let Some(reason) = self.blocked_reason() {
            list = list.push(notice(AMBER, CAUTION, reason));
        }
        let (color, symbol, title, confirm) = if disabling {
            (
                RED,
                theme::SHIELD_OFF,
                "Disable sandboxing?",
                act(None, "Disable sandboxing", theme::danger, ready.then_some(Message::Confirm)),
            )
        } else {
            (
                MINT,
                theme::SHIELD,
                "Review changes to Prism",
                act(None, label, theme::primary, ready.then_some(Message::Confirm)),
            )
        };
        self.frame_dialog(
            color,
            symbol,
            title.to_owned(),
            list.into(),
            vec![act(None, "Cancel", theme::secondary, Some(Message::CloseDialog)), confirm],
            window,
        )
    }

    /// Step 4: failed first, then changed, with Undo.
    fn result_dialog<'a>(&'a self, error: Option<&'a str>, window: Size) -> Element<'a, Message> {
        let Some(report) = &self.last else {
            return space().into();
        };
        let (failed, changed) = (report.failed(), report.changed());
        let (color, symbol, heading_text) = match (failed, report.undone) {
            (0, true) => (MINT, theme::DONE, "Changes undone".to_owned()),
            (0, false) if changed == 1 => (MINT, theme::DONE, "Made 1 change".to_owned()),
            (0, false) => (MINT, theme::DONE, format!("Made {changed} changes")),
            (_, true) => (RED, theme::FAILED, "Some changes couldn't be undone".to_owned()),
            (_, false) => (RED, theme::FAILED, "Some changes failed".to_owned()),
        };
        let mut list = column![].spacing(S12);
        if let Some(error) = error {
            list = list.push(notice(RED, theme::FAILED, self.short(error)));
        }
        for row in &report.rows {
            let (row_color, row_glyph) = match row.outcome {
                Outcome::Changed => (MINT, theme::CHECK),
                Outcome::Failed => (RED, theme::FAILED),
            };
            list = list.push(
                row![
                    small_badge(row_color, row_glyph),
                    column![strong(&row.what), small(self.short(&row.detail)).color(SOFT)].spacing(S4).width(Fill),
                ]
                .spacing(S12)
                .align_y(Center),
            );
        }
        if report.untouched > 0 {
            let line = match report.untouched {
                1 => "1 change left as it was. It stays in the list of things to fix.".to_owned(),
                n => format!("{n} changes left as they were. They stay in the list of things to fix."),
            };
            list = list.push(notice(MUTED, theme::INFO, line));
        }
        if changed > 0 && !report.undone {
            list = list.push(notice(
                MUTED,
                theme::INFO,
                "Takes effect at each instance's next launch. Each changed Prism file also has a one-time backup ending in .prism-sandbox.bak.".to_owned(),
            ));
        }
        let mut buttons = Vec::new();
        if !report.undo.is_empty() {
            buttons.push(act(Some(theme::UNDO), "Undo", theme::quiet, self.blocked.is_none().then_some(Message::Undo)));
        }
        buttons.push(act(None, "Done", theme::secondary, Some(Message::CloseDialog)));
        self.frame_dialog(color, symbol, heading_text, list.into(), buttons, window)
    }
}
