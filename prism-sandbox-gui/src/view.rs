//! Library-wide permission board, access review and Prism setup.

use iced::widget::{
    button, canvas, center, checkbox, column, container, mouse_area, opaque, responsive, row, scrollable, space, stack,
    text, text_input, tooltip,
};
use iced::{Center, Color, Element, Fill, Padding, Shrink, Size, Theme};

use crate::landscape::Landscape;
use crate::policy::{COMMON, Policy};
use crate::prism::{Blocked, ChangeId, Guard, Installed, Instance, Outcome, Wrap};
use crate::theme::{
    self, ACCENT, AMBER, BADGE, CAUTION, ICON, ICON_BADGE, ICON_HEADER, ICON_SMALL, MINT, MUTED, RED, S4, S8, S12, S16,
    S24, S32, SMALL_BADGE, SOFT, body, caption, display, heading, icon, mono, small, strong, title,
};
use crate::{
    App, Dialog, Edit, Filter, GRANTS, Message, Options, Origin, PERMISSIONS, PRESETS, Section, blocked_text, integrity,
};

type Style = fn(&Theme, button::Status) -> button::Style;

const COLUMNS: [&str; 3] = ["Worlds", "Network", "Sound + mic"];

fn cell_width(width: f32) -> f32 {
    if width < 720.0 { (width - 2.0 * S8) / 3.0 } else { width * 0.16 }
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

fn divider<'a>() -> Element<'a, Message> {
    container(space()).height(1).width(Fill).style(theme::rule).into()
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

/// One line of About: a check only when the file's SHA-256 is the expected one.
fn checksum<'a>(ok: bool, line: String) -> Element<'a, Message> {
    let (symbol, color, state) =
        if ok { (theme::CHECK, MINT, "SHA-256 matches") } else { (CAUTION, RED, "Not verified") };
    row![
        small_badge(color, symbol),
        column![mono(line).color(SOFT).wrapping(text::Wrapping::WordOrGlyph), small(state).color(color)]
            .spacing(S4)
            .width(Fill)
    ]
    .spacing(S12)
    .into()
}

/// Global setup or a blocking issue, never an instance permission.
struct Banner {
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
        self.focus.as_ref() == Some(message)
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
        container(content).padding(if wide { S16 } else { S8 }).width(Fill).style(theme::banner(banner.color)).into()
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
        let pad = if size.width >= 900.0 { S32 } else { S12 };
        let width = (size.width - pad * 2.0).min(theme::CONTENT_MAX);
        let short = size.height < 570.0 || width < 720.0;
        let gap = if short { S8 } else { S16 };
        let mut top = column![self.masthead(width)].spacing(gap);
        // A mismatched mod has its own alert, with buttons.
        if let Some(warning) = &self.integrity.warning
            && !(self.integrity.mismatch && self.integrity.app_ok && self.integrity.plugin_ok)
        {
            top = top.push(notice(RED, CAUTION, self.short(warning)));
        }
        let content = if let Some(folder) = &self.page {
            let mut details = column![].spacing(S16);
            for alert in self.alerts() {
                details = details.push(self.banner_view(alert, width - S16));
            }
            let details = details.push(match self.instance(folder) {
                Some(i) => self.details(i, width - S16),
                None => body("This instance is no longer available.").into(),
            });
            top.push(
                scrollable(container(details).padding(Padding { right: S16, ..Padding::ZERO }))
                    .id("details")
                    .direction(theme::scrollbar())
                    .style(theme::scroll)
                    .height(Fill),
            )
        } else {
            let visible = self.visible();
            for alert in self.alerts() {
                top = top.push(self.banner_view(alert, width));
            }
            if let Some(banner) = self.banner() {
                top = top.push(self.banner_view(banner, width));
            }
            if !self.prism.instances.is_empty() {
                top = top.push(self.tools(width, &visible));
            }
            let mut rows = column![];
            if visible.is_empty() {
                rows = rows.push(self.empty());
            } else {
                for i in visible {
                    rows = rows.push(divider()).push(self.pack(i, width));
                }
                rows = rows.push(divider());
            }
            let scroll =
                |items| scrollable(items).id("packs").direction(theme::scrollbar()).style(theme::scroll).height(Fill);
            if short { column![scroll(top.push(rows))] } else { top.push(scroll(rows)) }
        };
        let content = container(container(content).max_width(width)).center_x(Fill).padding([gap, pad]);
        let base = column![content, self.dock(width, pad)];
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

    fn masthead(&self, width: f32) -> Element<'_, Message> {
        let mut line = row![].align_y(Center).spacing(S8);
        if self.page.is_some() {
            line = line
                .push(self.place(small_act(Some(theme::UNDO), "Back", theme::secondary, Some(Message::Back)), false));
        }
        if width >= 440.0 || self.page.is_none() {
            line = line.push(icon(theme::SHIELD, ICON_HEADER, ACCENT)).push(title("Prism Sandbox"));
        }
        line = line.push(space::horizontal());
        if width >= 840.0
            && self.page.is_none()
            && self.prism.error.is_none()
            && self.locked.is_none()
            && self.prism.installed == Installed::Current
        {
            let protected = self.prism.instances.iter().filter(|i| self.editable(i)).count();
            line = line
                .push(icon(theme::SHIELD_CHECK, ICON, MINT))
                .push(strong(format!("{protected} sandboxed")).color(MINT));
        }
        line = line.push(self.place(small_act(Some(theme::INFO), "About", theme::quiet, Some(Message::About)), false));
        if width >= 580.0 && self.last.is_some() && self.draft.is_empty() {
            line = line.push(
                self.place(small_act(Some(theme::UNDO), "Prism history", theme::quiet, Some(Message::ShowLast)), false),
            );
        }
        if width >= 680.0 {
            for (label, step) in [("−".into(), -1), (format!("{}0%", self.zoom), 0), ("+".into(), 1)] {
                line = line.push(self.place(small_act(None, label, theme::quiet, Some(Message::Zoom(step))), false));
            }
        }
        line.into()
    }

    fn tools<'a>(&'a self, width: f32, visible: &[&Instance]) -> Element<'a, Message> {
        let input = text_input("Name, folder or version", &self.search)
            .id(crate::SEARCH)
            .on_input(Message::Search)
            .on_submit_maybe(visible.first().map(|i| Message::Inspect(i.folder.clone())))
            .icon(theme::search_icon())
            .padding([S8, S12])
            .size(theme::BODY_SIZE)
            .style(theme::input);
        self.focusable(&Some(Message::FocusSearch), false);
        let mut search = row![input].align_y(Center);
        if !self.search.is_empty() {
            search = search.push(
                self.place(small_act(Some(theme::CLOSE), "Clear", theme::quiet, Some(Message::ClearQuery)), false),
            );
        }
        let mut tabs = row![].spacing(S4);
        for (filter, label) in [
            (Filter::All, "All packs"),
            (Filter::Exposed, "No sandbox"),
            (Filter::Online, "Online"),
            (Filter::Microphone, "Mic access"),
            (Filter::Temporary, "Temporary"),
        ] {
            let count = self.prism.instances.iter().filter(|i| self.matches_filter(i, filter)).count();
            let message = Some(Message::Filter(filter));
            let focused = self.focusable(&message, false);
            let color = if filter == Filter::Exposed && count > 0 { RED } else { MUTED };
            tabs = tabs.push(
                button(row![strong(label), mono(count.to_string()).color(color)].align_y(Center).spacing(S8))
                    .padding(if width < 720.0 { [S4, S8] } else { [S8, S12] })
                    .style(theme::ring(theme::choice(self.filter == filter), focused))
                    .on_press_maybe(message),
            );
        }
        let tools: Element<'_, Message> = if width >= 950.0 {
            row![tabs, space::horizontal(), search.width(285)].align_y(Center).into()
        } else {
            column![search, tabs.wrap()].spacing(S8).into()
        };
        let mut labels = row![].spacing(S8).align_y(Center);
        if self.filter == Filter::Pending {
            labels = labels.push(strong("Pending").color(ACCENT));
        }
        if visible.iter().any(|i| self.selectable(i)) {
            let label = if self.marked.is_empty() { "Select all" } else { "Clear selection" };
            labels = labels.push(self.place(small_act(None, label, theme::quiet, Some(Message::MarkVisible)), false));
        }
        if !self.marked.is_empty() {
            labels = labels.push(self.place(
                small_act(None, format!("Edit {}…", self.marked.len()), theme::primary, Some(Message::EditMarked)),
                false,
            ));
        } else if width >= 840.0 {
            labels = labels.push(small(format!("{} shown", visible.len())).color(MUTED));
        }
        labels = labels.push(space::horizontal());
        if width >= 720.0 {
            labels = labels.push(
                container(
                    row![icon(theme::SHIELD, ICON, MINT), caption("Sandbox").color(SOFT)].spacing(S8).align_y(Center),
                )
                .center_x(100),
            );
            for (idx, name) in COLUMNS.iter().enumerate() {
                labels = labels.push(
                    container(
                        row![icon(PERMISSIONS[idx].glyph, ICON, theme::CAPABILITY[idx]), caption(*name).color(SOFT)]
                            .align_y(Center)
                            .spacing(S8),
                    )
                    .center_x(cell_width(width)),
                );
            }
        }
        column![tools, labels].spacing(S12).into()
    }

    fn pack<'a>(&'a self, i: &'a Instance, width: f32) -> Element<'a, Message> {
        let stacked = width < 720.0;
        let edit = self.editable(i);
        let dirty = self.draft.contains_key(&i.folder);
        let mut head = row![].spacing(S8).align_y(Center);
        if self.selectable(i) {
            let mark = Message::Mark(i.folder.clone());
            let focused = self.focusable(&Some(mark.clone()), false);
            let tick =
                checkbox(self.marked.contains(&i.folder)).on_toggle(move |_| mark.clone()).style(theme::tick(focused));
            head = head.push(container(tick).center(S32));
        } else {
            head = head.push(container(icon(theme::SHIELD_OFF, ICON_BADGE, RED)).center(S32));
        }
        let room = if stacked { width } else { width - 3.0 * (cell_width(width) + S8) };
        let limit = fits(room - 224.0, theme::BODY_SIZE);
        let mut identity =
            column![heading(ellipsize(&i.name, limit)).color(theme::TEXT).wrapping(text::Wrapping::None)]
                .spacing(2)
                .width(Fill)
                .clip(true);
        let meta = if i.meta.is_empty() { &i.folder } else { &i.meta };
        let (subtitle, color) = if i.hooks {
            ("Hooks outside sandbox", AMBER)
        } else if dirty {
            ("Pending review", ACCENT)
        } else if edit && self.config.get(&i.folder).is_some_and(|p| p.exceptions() > 0) {
            ("Host exceptions", AMBER)
        } else if i.flags != Options::default() {
            ("Command flags", AMBER)
        } else {
            (meta.as_str(), MUTED)
        };
        identity = identity.push(small(ellipsize(subtitle, limit + 3)).color(color).wrapping(text::Wrapping::None));
        let inspect = Some(Message::Inspect(i.folder.clone()));
        let focused = self.focusable(&inspect, false);
        let pack =
            button(row![canvas(Landscape(&i.folder)).width(40).height(40), identity].spacing(S12).align_y(Center))
                .padding(S8)
                .width(Fill)
                .on_press_maybe(inspect)
                .style(theme::ring(theme::quiet, focused));
        head = head.push(tip(pack, format!("{} · {} · Open details", i.name, i.folder))).width(Fill);
        let mut cells = row![].align_y(Center).spacing(S8);
        if edit {
            let action = self.review_button("On", Origin::Disable(vec![i.folder.clone()]), theme::quiet);
            let focused = self.focusable(&action.message, false);
            let toggle = button(
                container(row![glyph(theme::SHIELD_CHECK, ICON), strong("On")].align_y(Center).spacing(S8))
                    .center_x(Fill),
            )
            .width(100)
            .padding([S8, S4])
            .on_press_maybe(action.message)
            .style(theme::ring(theme::cell(MINT, true, false), focused));
            head = head.push(tip(
                toggle,
                if self.draft.is_empty() {
                    "Disable sandboxing for this instance…".into()
                } else {
                    "Save or discard edits before changing Prism.".into()
                },
            ));
            let proposed = self.proposed(i).base.flags();
            let current = self.granted(i).base.flags();
            for (idx, p) in PERMISSIONS.iter().enumerate() {
                let on = proposed[idx];
                let forced = i.flags.flags()[idx];
                let changed = on != current[idx];
                let msg = (!forced).then(|| Message::Toggle(i.folder.clone(), idx));
                let focused = self.focusable(&msg, false);
                let mut label = row![].align_y(Center).spacing(S4);
                if forced || changed || stacked {
                    label = label.push(glyph(
                        if forced {
                            theme::LOCK
                        } else if changed {
                            theme::CHECK
                        } else {
                            p.glyph
                        },
                        ICON_SMALL,
                    ));
                }
                label = label.push(caption(p.states[on as usize]));
                let control = button(container(label).center_x(Fill))
                    .padding([S8, S4])
                    .width(cell_width(width))
                    .on_press_maybe(msg)
                    .style(theme::ring(theme::cell(theme::CAPABILITY[idx], on, changed), focused));
                let hint = if forced {
                    "Set by Prism’s launch command. Open the pack to move it here."
                } else if on {
                    p.open
                } else {
                    p.sealed
                };
                cells = cells.push(tip(control, format!("{} · {hint}", p.title)));
            }
        } else {
            let status = match &i.guard {
                Guard::Exposed(_) => "No sandbox · full access",
                Guard::Unreadable(_) => "Can’t read command",
                _ => "Invalid settings",
            };
            cells = cells.push(strong(status).color(RED));
            if self.draft.is_empty() && self.protectable(i) {
                let origin = Origin::Protect(vec![i.folder.clone()]);
                let action = Act { small: true, ..self.review_button("Protect…", origin, theme::secondary) };
                cells = cells.push(self.place(action, false));
            }
            cells = cells.push(space::horizontal()).width(3.0 * cell_width(width) + 2.0 * S8);
        }
        if stacked {
            column![head, cells].spacing(S4).padding([S8, 0.0]).into()
        } else {
            row![head, cells].spacing(S8).align_y(Center).padding([S4, 0.0]).into()
        }
    }

    fn dock(&self, width: f32, pad: f32) -> Element<'_, Message> {
        let mut actions = row![].spacing(S8).align_y(Center);
        let n = self.draft.len();
        let status = if n > 0 {
            if self.filter != Filter::Pending {
                actions =
                    actions.push(self.place(
                        small_act(None, "Show edits", theme::quiet, Some(Message::Filter(Filter::Pending))),
                        false,
                    ));
            }
            actions = actions
                .push(self.place(small_act(None, "Discard", theme::quiet, Some(Message::Discard)), false))
                .push(self.place(act(None, "Review access…", theme::primary, Some(Message::ReviewAccess)), false));
            format!("Unsaved changes in {n} pack{}", if n == 1 { "" } else { "s" })
        } else if (width < 720.0 || self.prism.instances.is_empty())
            && self.notice.is_none()
            && self.undo_access.is_empty()
        {
            return space().into();
        } else {
            if !self.undo_access.is_empty() {
                actions = actions.push(self.place(
                    small_act(Some(theme::UNDO), "Undo", theme::secondary, Some(Message::UndoPermission)),
                    false,
                ));
            }
            self.notice.as_ref().map(|n| self.short(n)).unwrap_or_else(|| {
                if self.page.is_some() {
                    "Sandboxing protects your computer from mods, not the instance itself.".into()
                } else {
                    "Open a pack to configure it. Shift-click to select a range.".into()
                }
            })
        };
        let text = body(status).color(if n > 0 { ACCENT } else { SOFT }).width(Fill);
        let line: Element<'_, Message> = if width < 560.0 {
            column![text, actions.wrap()].spacing(S8).into()
        } else {
            row![text, actions].align_y(Center).spacing(S12).into()
        };
        container(container(line).max_width(width)).center_x(Fill).padding([S12, pad]).style(theme::change_bar).into()
    }

    /// Opens the review of `origin`'s changes. Off while access edits are unsaved.
    fn review_button(&self, label: impl Into<String>, origin: Origin, style: Style) -> Act {
        act(
            None,
            label,
            style,
            (self.draft.is_empty() && !matches!(self.blocked, Some(Blocked::Path(_))))
                .then_some(Message::Review(origin)),
        )
    }

    /// Runs without the sandbox, and the app can change that.
    fn protectable(&self, i: &Instance) -> bool {
        self.locked.is_none()
            && self.prism.configured
            && matches!(i.guard, Guard::Exposed(_))
            && !matches!(self.blocked, Some(Blocked::Path(_)))
    }

    /// The sentence under a disabled Prism button.
    fn blocked_reason(&self) -> Option<String> {
        self.blocked.as_ref().map(|blocked| self.short(&blocked_text(blocked)))
    }

    /// `detail`, plus why it has to wait. Review is read-only: only confirmation needs Prism closed.
    fn then(&self, detail: &str) -> String {
        match self.blocked_reason() {
            Some(reason) => format!("{detail} {reason}"),
            None => detail.to_owned(),
        }
    }

    /// Files that are not the ones this app came with. Shown on every page, each with its fix.
    fn alerts(&self) -> Vec<Banner> {
        let prism = &self.prism;
        let mut alerts = Vec::new();
        let wrapper = self.tilde(&prism.wrapper);
        let used = matches!(prism.global, Wrap::Sandbox(_))
            || prism.instances.iter().any(|i| matches!(i.guard, Guard::Global | Guard::Own));
        let script = match prism.installed {
            Installed::Outdated => Some((
                "Sandbox script doesn’t match this app",
                format!(
                    "The SHA-256 of {wrapper} differs. It’s from another version, or something changed it. If you just updated the app, restart it first. Updating keeps each pack’s access."
                ),
                "Update the sandbox…",
            )),
            Installed::Copied => Some((
                "Sandbox script won’t update by itself",
                format!(
                    "{wrapper} is a copy. Update it once to link it to the installed package. From then on, package updates include it."
                ),
                "Update the sandbox…",
            )),
            Installed::Missing if used => Some((
                "Sandbox script missing",
                format!("Sandboxed packs can’t start until it is installed at {wrapper}."),
                "Install the sandbox…",
            )),
            _ => None,
        };
        if let Some((title, detail, label)) = script
            && prism.error.is_none()
            && self.locked.is_none()
            && !matches!(self.blocked, Some(Blocked::Path(_)))
        {
            alerts.push(Banner {
                color: RED,
                symbol: CAUTION,
                title: title.to_owned(),
                detail: if self.draft.is_empty() {
                    self.then(&detail)
                } else {
                    format!("{detail} Save or discard access changes first.")
                },
                buttons: vec![self.review_button(label, Origin::Script, theme::primary)],
            });
        }
        if self.integrity.mismatch {
            let ready = self.blocked.is_none();
            alerts.push(Banner {
                color: RED,
                symbol: CAUTION,
                title: "SandboxCheck doesn’t match this app".to_owned(),
                detail: self.then(
                    "The SHA-256 of mods/sandboxcheck.jar differs. It’s from another version, or something changed it.",
                ),
                buttons: vec![
                    act(None, "Remove", theme::danger, ready.then_some(Message::RepairPlugin(false))),
                    act(
                        None,
                        "Update SandboxCheck",
                        theme::primary,
                        (ready && self.integrity.plugin_ok).then_some(Message::RepairPlugin(true)),
                    ),
                ],
            });
        }
        alerts
    }

    /// The one banner, by priority. None when everything is fine.
    fn banner(&self) -> Option<Banner> {
        let prism = &self.prism;
        let (total, exposed) = (prism.instances.len(), prism.exposed());
        let review = |label: &str, origin| vec![self.review_button(label, origin, theme::primary)];
        let then = |detail: &str| self.then(detail);
        let banner = |color, symbol, title: String, detail: String, buttons: Vec<Act>| {
            let detail = if !buttons.is_empty() && !self.draft.is_empty() {
                "Save or discard access changes before editing Prism.".into()
            } else {
                detail
            };
            Some(Banner { color, symbol, title, detail, buttons })
        };
        let default_pending = self.plan.get(&ChangeId::Default).is_some() && !matches!(prism.global, Wrap::Sandbox(_));
        if let Some(error) = &prism.error {
            banner(RED, CAUTION, "Prism's files can't be read".to_owned(), self.short(error), vec![])
        } else if let Some(problem) = &self.locked {
            banner(
                RED,
                theme::BROKEN_FILE,
                "Sandboxed games can’t start".to_owned(),
                format!(
                    "{}. Correct the settings file and return here, or reset it to start over.",
                    self.short(problem)
                ),
                vec![
                    act(None, "Reset settings file…", theme::danger, Some(Message::AskReset)),
                    act(Some(theme::COPY), "Copy path", theme::quiet, Some(Message::CopyPath)),
                ],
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
            banner(RED, CAUTION, title, detail, vec![])
        } else if total == 0 && default_pending {
            let detail =
                then("Use the sandbox by default for new packs. You’ll see the files before anything changes.");
            let buttons = review("Set up the sandbox…", Origin::Default);
            banner(ACCENT, theme::SHIELD, "Set up Prism Sandbox".to_owned(), detail, buttons)
        } else if exposed > 0 {
            let title = format!("{exposed} of {total} not sandboxed");
            let detail = then("Mods in these packs can reach everything you can.");
            let label = if exposed == 1 { "Protect 1 pack…".into() } else { format!("Protect {exposed} packs…") };
            banner(RED, theme::SHIELD_OFF, title, detail, review(&label, Origin::Exposed))
        } else if default_pending {
            let detail = then("Prism’s default command doesn’t run the sandbox. Your current packs aren’t affected.");
            let buttons = review("Protect new packs…", Origin::Default);
            banner(AMBER, CAUTION, "New packs start without the sandbox".to_owned(), detail, buttons)
        } else if !self.scope(&Origin::Flags(None)).changes.is_empty() {
            let detail = then("A launch command forces some permissions on. Move them into the app to change them.");
            let buttons = review("Move into the app…", Origin::Flags(None));
            banner(AMBER, CAUTION, "Command flags active".to_owned(), detail, buttons)
        } else {
            None
        }
    }

    fn edits(&self, forced: Options, width: f32) -> Element<'_, Message> {
        let mut choices = column![heading("Play profiles")].spacing(S12);
        for ((name, profile), detail) in PRESETS.into_iter().zip([
            "Temporary worlds · offline · muted",
            "Keep worlds · offline · sound and mic",
            "Default · keep worlds · online · sound and mic",
        ]) {
            let enabled = profile.or(forced) == profile;
            let action = self.place(
                small_act(
                    None,
                    name,
                    theme::secondary,
                    enabled.then_some(Message::Stage(Edit::Profile(profile.into()))),
                ),
                false,
            );
            let note = small(detail).color(SOFT).width(Fill);
            if width < 440.0 {
                choices = choices.push(column![action, note].spacing(S4));
            } else {
                choices = choices.push(row![container(action).width(150), note].align_y(Center));
            }
        }
        if let Some(error) = &self.profile_error {
            choices = choices.push(notice(RED, CAUTION, format!("Cannot use profiles.json: {error}")));
        }
        for (name, profile) in &self.profiles {
            let enabled = profile.base.or(forced) == profile.base;
            let apply = self.place(
                small_act(
                    None,
                    name,
                    theme::secondary,
                    enabled.then(|| Message::Stage(Edit::Profile(profile.clone()))),
                ),
                false,
            );
            let mut line = row![apply].align_y(Center).spacing(S8);
            if self.section == Section::Profiles && self.page.is_some() {
                line =
                    line.push(self.place(
                        small_act(None, "Delete…", theme::danger, Some(Message::AskDelete(name.clone()))),
                        false,
                    ));
            }
            choices = choices.push(column![line.wrap(), self.contents(profile)].spacing(S4));
        }
        if forced != Options::default() {
            choices = choices.push(notice(
                AMBER,
                theme::LOCK,
                "Launch flags lock some permissions. Move them into the app before restricting them.".into(),
            ));
        }
        choices.into()
    }

    /// Everything a profile holds: access, shared paths and danger zone, by name.
    fn contents(&self, policy: &Policy) -> Element<'static, Message> {
        let or_none = |items: Vec<String>| if items.is_empty() { "none".to_owned() } else { items.join(", ") };
        let states: Vec<_> = PERMISSIONS.iter().zip(policy.base.flags()).map(|(p, on)| p.states[on as usize]).collect();
        let mounts = policy.mounts.iter().map(|m| {
            let mode = if m.writable { "read/write" } else { "read only" };
            format!("{} ({mode})", self.tilde(m.path.as_ref()))
        });
        let grants =
            GRANTS.iter().filter(|(id, ..)| policy.allow.contains(*id)).map(|(_, label, _)| (*label).to_owned());
        let line = |label, value: String, open: bool| {
            small(format!("{label}: {value}"))
                .color(if open { AMBER } else { SOFT })
                .wrapping(text::Wrapping::WordOrGlyph)
        };
        column![
            line("Access", states.join(" · "), false),
            line("Shared paths", or_none(mounts.collect()), !policy.mounts.is_empty()),
            line("Danger zone", or_none(grants.collect()), !policy.allow.is_empty()),
        ]
        .spacing(S4)
        .into()
    }

    fn batch(&self, width: f32) -> Element<'_, Message> {
        let marked = || self.prism.instances.iter().filter(|i| self.marked.contains(&i.folder));
        let folders = |guard: &dyn Fn(&Instance) -> bool| -> Vec<String> {
            marked().filter(|i| guard(i)).map(|i| i.folder.clone()).collect()
        };
        let (on, off) = (folders(&|i| self.editable(i)), folders(&|i| self.protectable(i)));
        let (active, exposed) = (on.len(), off.len());
        let mut switch = row![].spacing(S8);
        for (label, count, origin) in
            [("Turn off", active, Origin::Disable(on)), ("Turn on", exposed, Origin::Protect(off))]
        {
            let action = self.review_button(format!("{label} for {count}…"), origin, theme::secondary);
            let message = action.message.filter(|_| count > 0);
            switch = switch.push(self.place(Act { small: true, message, ..action }, true));
        }
        let mut sandbox = column![
            heading("Sandbox"),
            small(format!("{active} on · {} off", self.marked.len() - active)).color(SOFT),
            switch
        ]
        .spacing(S8);
        if !self.draft.is_empty() {
            sandbox = sandbox.push(small("Save or discard access changes before turning it on or off.").color(AMBER));
        }
        if active == 0 {
            return sandbox.push(small("Turn the sandbox on to set access.").color(SOFT)).into();
        }
        let forced = marked().fold(Options::default(), |a, i| a.or(i.flags));
        let mut list = column![
            sandbox,
            divider(),
            body(if active == self.marked.len() {
                "Or change access. You’ll review it before saving.".to_owned()
            } else {
                format!("Or change access. This skips packs with the sandbox off, so it applies to {active}.")
            })
            .color(SOFT)
        ]
        .spacing(S16);
        for (idx, p) in PERMISSIONS.iter().enumerate() {
            let mut buttons = row![].spacing(S8);
            for on in [false, true] {
                let allowed = on || !forced.flags()[idx];
                let action = small_act(
                    None,
                    p.states[on as usize],
                    theme::secondary,
                    allowed.then_some(Message::Stage(Edit::Set(idx, on))),
                );
                buttons = buttons.push(self.place(action, true));
            }
            list = list.push(column![heading(p.title), buttons].spacing(S8));
        }
        list.push(divider()).push(self.edits(forced, width)).into()
    }

    fn access_review(&self) -> Element<'_, Message> {
        let mut content = column![body("Changes apply on the next launch.").color(SOFT)].spacing(S12);
        if let Some(error) = &self.save_error {
            content = content.push(notice(RED, CAUTION, self.short(error)));
        }
        let mut changes = column![].spacing(S12);
        let mut effects = [[false; 2]; 3];
        for i in &self.prism.instances {
            if !self.draft.contains_key(&i.folder) {
                continue;
            }
            changes = changes.push(divider()).push(heading(&i.name)).push(mono(&i.folder).color(MUTED));
            let current = self.granted(i);
            let proposed = self.proposed(i);
            for &(id, label, risk) in GRANTS {
                if current.allow.contains(id) != proposed.allow.contains(id) {
                    changes = changes.push(if proposed.allow.contains(id) {
                        notice(RED, CAUTION, format!("Allow: {label}. {risk}"))
                    } else {
                        notice(MINT, theme::SHIELD, format!("Revoke: {label}"))
                    });
                }
            }
            for (action, from, to, color) in
                [("Remove", &current.mounts, &proposed.mounts, MINT), ("Share", &proposed.mounts, &current.mounts, RED)]
            {
                for m in from.iter().filter(|m| !to.contains(m)) {
                    let mode = if m.writable {
                        "read/write · mods can change or delete files"
                    } else {
                        "read only · mods can read files"
                    };
                    changes = changes.push(notice(color, theme::INFO, format!("{action} {} ({mode})", m.path)));
                }
            }
            for (idx, p) in PERMISSIONS.iter().enumerate() {
                let before = current.base.flags()[idx];
                let after = proposed.base.flags()[idx];
                if before == after {
                    continue;
                }
                effects[idx][after as usize] = true;
                changes = changes.push(
                    row![
                        icon(p.glyph, ICON, theme::CAPABILITY[idx]),
                        strong(p.title).width(Fill),
                        small(p.states[before as usize]).color(MUTED),
                        small("to").color(MUTED),
                        strong(p.states[after as usize]).color(ACCENT)
                    ]
                    .align_y(Center)
                    .spacing(S8),
                );
            }
        }
        for (p, states) in PERMISSIONS.iter().zip(effects) {
            for (changed, explanation) in states.into_iter().zip([p.sealed, p.open]) {
                if changed {
                    content = content.push(notice(AMBER, p.glyph, explanation.to_owned()));
                }
            }
        }
        content.push(changes).into()
    }

    fn sandbox_check(&self) -> Element<'_, Message> {
        let active = self.integrity.available && self.blocked.is_none();
        let focused = self.focusable(&active.then_some(Message::Plugin), false);
        let plugin = checkbox(self.integrity.installed)
            .label("Install SandboxCheck")
            .on_toggle_maybe(active.then_some(|_| Message::Plugin))
            .style(theme::tick(focused));
        let mut check = column![plugin,
            small("Optional · stops the game on known exposures, including some deliberate exceptions. It adds no protection. Changes the mods folder immediately.").color(SOFT),
            small(self.integrity.requirement.unwrap_or(&self.integrity.plugin)).color(MUTED).wrapping(text::Wrapping::WordOrGlyph)].spacing(S8);
        if let Some(reason) = self.blocked_reason() {
            check = check.push(small(reason).color(AMBER));
        }
        container(check).padding(S16).width(Fill).style(theme::banner(theme::CAPABILITY[1])).into()
    }

    /// The pack's sandbox as one shield: green while on, red and struck through while off.
    fn shield<'a>(&'a self, i: &'a Instance) -> Element<'a, Message> {
        let on = matches!(i.guard, Guard::Global | Guard::Own);
        let folders = vec![i.folder.clone()];
        let origin = if on { Origin::Disable(folders) } else { Origin::Protect(folders) };
        let message = self
            .review_button("", origin, theme::quiet)
            .message
            .filter(|_| if on { self.locked.is_none() } else { self.protectable(i) });
        let hint = match (&i.guard, message.is_some()) {
            (Guard::Unreadable(_), _) => "Can’t tell whether the sandbox is on.",
            (_, false) if !self.draft.is_empty() => "Save or discard edits before turning the sandbox on or off.",
            (_, true) if on => "Sandbox is on. Click to turn it off…",
            (_, true) => "Sandbox is off. Click to turn it on…",
            (_, false) if on => "Sandbox is on.",
            (_, false) => "Sandbox is off.",
        };
        let (symbol, color) = if on { (theme::SHIELD_CHECK, MINT) } else { (theme::SHIELD_OFF, RED) };
        let focused = self.focusable(&message, false);
        let toggle = button(glyph(symbol, ICON_HEADER))
            .padding(S8)
            .on_press_maybe(message)
            .style(theme::ring(theme::cell(color, true, false), focused));
        tip(toggle, hint.to_owned())
    }

    /// Paths and the instance's command, in mono, cut in the middle to fit.
    fn details<'a>(&'a self, instance: &'a Instance, width: f32) -> Element<'a, Message> {
        let command = match &instance.guard {
            Guard::Own => "This instance's own command, which runs the sandbox".to_owned(),
            Guard::Global => "Prism's default command, which runs the sandbox".to_owned(),
            Guard::Exposed(why) | Guard::Unreadable(why) => why.clone(),
        };
        let line = |label: &'a str, value: String| -> Element<'a, Message> {
            column![caption(label).color(MUTED), tip(mono(middle(&value, mono_fits(width))).color(SOFT), value)]
                .spacing(S4)
                .into()
        };
        let summary = column![
            display(&instance.name),
            mono(format!("{}   /   instances/{}", instance.meta, instance.folder)).color(SOFT)
        ]
        .spacing(S4)
        .width(Fill);
        let mut details = column![
            row![canvas(Landscape(&instance.folder)).width(64).height(64), summary, self.shield(instance)]
                .spacing(S16)
                .align_y(Center),
        ]
        .spacing(S16)
        .width(Fill);
        if let Some(error) = &self.page_error {
            details = details.push(notice(RED, CAUTION, self.short(error)));
        }
        if let Some(error) = &self.locked {
            details = details.push(notice(RED, CAUTION, self.short(error)));
        }
        if instance.hooks {
            details = details.push(notice(
                AMBER,
                CAUTION,
                "Pre-launch or post-exit commands run outside the sandbox. Check Custom commands in Prism.".into(),
            ));
        }
        if self.editable(instance) {
            let policy = self.proposed(instance);
            let mut tabs = row![].spacing(S8);
            for (section, label) in [
                (Section::Access, "Access"),
                (Section::Profiles, "Profiles"),
                (Section::Mounts, "Shared paths"),
                (Section::Danger, "Danger zone"),
            ] {
                let msg = Some(Message::Section(section));
                let focused = self.focusable(&msg, false);
                let mut label = strong(label);
                if section == Section::Danger {
                    label = label.color(RED);
                }
                tabs = tabs.push(
                    button(label)
                        .padding([S8, S12])
                        .style(theme::ring(theme::choice(self.section == section), focused))
                        .on_press_maybe(msg),
                );
            }
            details = details.push(tabs.wrap()).push(divider());
            if policy.exceptions() > 0 {
                details = details.push(notice(
                    AMBER,
                    CAUTION,
                    format!(
                        "Host exceptions: {} · Shared paths: {}. Check both before launching.",
                        policy.allow.len(),
                        policy.mounts.len()
                    ),
                ));
            }
            match self.section {
                Section::Profiles => {
                    self.focusable(&Some(Message::FocusName), false);
                    let name = self.profile_name.trim();
                    let label = if self.profiles.contains_key(name) { "Replace profile" } else { "Save profile" };
                    return details.push(title("Save this pack’s setup as a profile"))
                        .push(body("Saves everything below, including unsaved changes. Applying a profile replaces all of it; changing the profile later won’t affect packs.").color(SOFT))
                        .push(self.contents(&policy))
                        .push(text_input("Profile name", &self.profile_name).id("profile").on_input(Message::ProfileName).padding(S12).style(theme::input))
                        .push(self.place(act(None,label,theme::primary,(!name.is_empty() && self.profile_error.is_none()).then_some(Message::SaveProfile)),false))
                        .push(divider()).push(self.edits(instance.flags,width)).into();
                }
                Section::Danger => {
                    details = details.push(container(column![heading("Host access · off by default").color(RED),body("Each checked exception weakens isolation. Broad grants include narrower ones. Only allow what you trust every mod in this pack to use.").color(SOFT)].spacing(S4)).padding(S16).width(Fill).style(theme::banner(RED)));
                    for &(id, label, risk) in GRANTS {
                        let focused = self.focusable(&Some(Message::Grant(id)), false);
                        let tick = checkbox(policy.allow.contains(id))
                            .label(label)
                            .on_toggle(move |_| Message::Grant(id))
                            .style(theme::tick(focused));
                        if width >= 640.0 {
                            details = details.push(
                                row![container(tick).width(236), small(risk).color(SOFT).width(Fill)]
                                    .align_y(Center)
                                    .spacing(S8),
                            );
                        } else {
                            details = details.push(column![tick, small(risk).color(SOFT)].spacing(S4));
                        }
                    }
                    return details.into();
                }
                Section::Mounts => {
                    self.focusable(&Some(Message::FocusPath), false);
                    let add = |label, writable| {
                        self.place(
                            small_act(
                                None,
                                label,
                                if writable { theme::danger } else { theme::secondary },
                                (!self.mount_path.is_empty()).then_some(Message::AddMount(writable)),
                            ),
                            false,
                        )
                    };
                    let current = self.granted(instance).mounts;
                    let access = |mounts: &[crate::policy::Mount], path: &str| {
                        mounts.iter().find(|m| m.path == path).map(|m| m.writable)
                    };
                    let mut table = column![row![
                        caption("Common folders").color(MUTED),
                        space::horizontal(),
                        caption("Access").color(MUTED)
                    ]]
                    .spacing(S12);
                    for ((name, _, why), path) in COMMON.iter().zip(&self.common) {
                        let (now, saved) = (access(&policy.mounts, path), access(&current, path));
                        let mut choices = row![].spacing(S4);
                        for (label, value, color) in
                            [("None", None, MINT), ("Read only", Some(false), AMBER), ("Read/write", Some(true), RED)]
                        {
                            let message = Some(Message::Share(path.clone(), value));
                            let focused = self.focusable(&message, false);
                            let (chosen, changed) = (now == value, now == value && now != saved);
                            choices = choices.push(
                                button(container(caption(label)).center_x(Fill))
                                    .width(96)
                                    .padding([S8, S4])
                                    .on_press_maybe(message)
                                    .style(theme::ring(theme::cell(color, chosen, changed), focused)),
                            );
                        }
                        let text = column![
                            heading(*name),
                            mono(self.tilde(path.as_ref())).color(SOFT),
                            small(*why).color(MUTED)
                        ]
                        .spacing(S4)
                        .width(Fill);
                        let line: Element<'_, Message> = if width < 560.0 {
                            column![text, choices].spacing(S8).into()
                        } else {
                            row![text, choices].spacing(S16).align_y(Center).into()
                        };
                        table = table.push(divider()).push(line);
                    }
                    details = details
                        .push(container(table).padding(S16).width(Fill).style(theme::badge(theme::EDGE)))
                        .push(title("Other files and folders"))
                        .push(body("Bubblewrap mounts the path at the same location. Mods can read everything inside. With write access they can also change or delete it.").color(SOFT))
                        .push(text_input("Absolute path · no links", &self.mount_path).id("path").on_input(Message::MountPath).padding(S12).style(theme::input))
                        .push(row![add("Add read only",false),add("Add read/write",true)].spacing(S12).wrap())
                        .push(divider());
                    let others: Vec<_> = policy.mounts.into_iter().filter(|m| !self.common.contains(&m.path)).collect();
                    if others.is_empty() {
                        details = details.push(small("No other paths shared.").color(MUTED));
                    }
                    for m in others {
                        let mode =
                            if m.writable { strong("Read/write").color(RED) } else { strong("Read only").color(MINT) };
                        details = details.push(
                            row![
                                column![mode, mono(m.path.clone()).color(SOFT)].width(Fill),
                                self.place(
                                    small_act(None, "Remove", theme::secondary, Some(Message::RemoveMount(m.path))),
                                    false
                                )
                            ]
                            .align_y(Center)
                            .spacing(S8),
                        );
                    }
                    return details.into();
                }
                Section::Access => {}
            }
            if instance.flags != Options::default() && self.draft.is_empty() {
                let origin = Origin::Flags(instance.own.then(|| instance.folder.clone()));
                details =
                    details.push(self.place(self.review_button("Move into the app…", origin, theme::secondary), false));
            }
            let current = self.granted(instance);
            for (idx, p) in PERMISSIONS.iter().enumerate() {
                let on = policy.base.flags()[idx];
                let color = theme::CAPABILITY[idx];
                let msg = (!instance.flags.flags()[idx]).then(|| Message::Toggle(instance.folder.clone(), idx));
                let focused = self.focusable(&msg, false);
                let state = if msg.is_none() {
                    format!("{} · locked", p.states[on as usize])
                } else {
                    p.states[on as usize].to_owned()
                };
                let control = button(container(strong(state)).center_x(Fill))
                    .width(158)
                    .padding(S8)
                    .style(theme::ring(theme::cell(color, on, on != current.base.flags()[idx]), focused))
                    .on_press_maybe(msg);
                let text = column![heading(p.title), small(if on { p.open } else { p.sealed }).color(SOFT)]
                    .spacing(S4)
                    .width(Fill);
                if width < 520.0 {
                    details = details.push(column![text, control].spacing(S8));
                } else {
                    details = details.push(row![badge(color, p.glyph), text, control].spacing(S16).align_y(Center));
                }
            }
            details = details
                .push(self.sandbox_check())
                .push(small("Game and mod settings persist even with temporary worlds.").color(MUTED));
        } else if let Guard::Exposed(_) = instance.guard {
            details = details.push(notice(
                RED,
                theme::SHIELD_OFF,
                "Mods can read your files, use your network and change other instances.".into(),
            ));
            if self.locked.is_none() {
                if self.draft.is_empty() && self.protectable(instance) {
                    let origin = Origin::Protect(vec![instance.folder.clone()]);
                    details = details.push(self.place(self.review_button("Protect…", origin, theme::primary), false));
                }
                details = details.push(self.sandbox_check()).push(heading("After sandboxing"));
                let policy = self.settings(&instance.folder);
                if policy.exceptions() > 0 {
                    details = details.push(notice(
                        AMBER,
                        CAUTION,
                        format!("{} saved host exceptions will still apply.", policy.exceptions()),
                    ));
                }
                for (p, on) in PERMISSIONS.iter().zip(policy.base.flags()) {
                    details = details.push(notice(MUTED, p.glyph, format!("{}: {}", p.title, p.states[on as usize])));
                }
            }
        }
        details = details.push(divider()).push(
            column![
                column![caption("Launch command").color(MUTED), body(command).color(SOFT)].spacing(S4),
                line("Settings file", self.tilde(&self.config_path)),
                self.place(small_act(Some(theme::COPY), "Copy path", theme::secondary, Some(Message::CopyPath)), false),
                line("Sandbox script", self.tilde(&self.prism.wrapper)),
            ]
            .spacing(S12),
        );
        let unused = self.unused().len();
        if unused == 0 || self.locked.is_some() || !self.draft.is_empty() {
            return details.into();
        }
        let text = match unused {
            1 => "1 entry in the settings file is for a folder that no longer exists.".to_owned(),
            n => format!("{n} entries in the settings file are for folders that no longer exist."),
        };
        details = details.push(small(text).color(SOFT)).push(
            self.place(small_act(None, "Remove unused entries…", theme::danger, Some(Message::AskRemoveUnused)), false),
        );
        details.into()
    }

    fn empty(&self) -> Element<'_, Message> {
        if !self.prism.instances.is_empty() {
            return container(
                column![
                    icon(theme::SEARCH, ICON_HEADER, MUTED),
                    title("No matching instances"),
                    self.place(
                        act(None, "Clear search and filter", theme::secondary, Some(Message::ClearSearch)),
                        false
                    )
                ]
                .spacing(S12)
                .align_x(Center),
            )
            .center_x(Fill)
            .padding(S32)
            .into();
        }
        let folder = self.tilde(&self.home.join(".local/share/PrismLauncher/instances"));
        let empty = column![
            canvas(Landscape("home")).width(78).height(78),
            display("No instances yet"),
            body("Create or import a pack in Prism Launcher. It’ll appear here when you return.").color(SOFT),
            mono(folder).color(MUTED),
        ]
        .spacing(S16);
        container(container(empty).max_width(theme::DIALOG_MAX)).padding(S24).center_x(Fill).into()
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
            Dialog::Quit => self.frame_dialog(
                AMBER,
                CAUTION,
                "Discard unsaved access changes?".into(),
                body("Keep editing to review and save your changes. Quitting leaves the settings file unchanged.").into(),
                vec![
                    act(None, "Keep editing", theme::secondary, Some(Message::CloseDialog)),
                    act(None, "Discard and quit", theme::danger, Some(Message::Quit)),
                ],
                window,
            ),
            Dialog::Batch => {
                let width = theme::DIALOG_MAX.min(window.width - 2.0 * S16) - 2.0 * S24;
                self.frame_dialog(
                    ACCENT,
                    theme::SHIELD,
                    format!("Edit {} pack{}", self.marked.len(), if self.marked.len() == 1 { "" } else { "s" }),
                    self.batch(width),
                    vec![act(None, "Cancel", theme::secondary, Some(Message::CloseDialog))],
                    window,
                )
            }
            Dialog::Access => {
                let save = if self.save_error.is_some() { "Try again" } else { "Save changes" };
                self.frame_dialog(
                    ACCENT,
                    theme::SHIELD,
                    match self.draft.len() {
                        1 => "Review access · 1 pack".into(),
                        n => format!("Review access · {n} packs"),
                    },
                    self.access_review(),
                    vec![
                        act(None, "Keep editing", theme::secondary, Some(Message::CloseDialog)),
                        act(None, save, theme::primary, Some(Message::ApplyAccess)),
                    ],
                    window,
                )
            }
            Dialog::DeleteProfile(name) => self.frame_dialog(
                RED,
                CAUTION,
                "Delete profile?".into(),
                body(format!("Delete “{name}”? This does not change any instance.")).into(),
                vec![
                    act(None, "Cancel", theme::secondary, Some(Message::CloseDialog)),
                    act(None, "Delete profile", theme::danger, Some(Message::DeleteProfile)),
                ],
                window,
            ),
            Dialog::About => self.frame_dialog(
                MINT,
                theme::SHIELD,
                format!("Prism Sandbox · v{}", env!("CARGO_PKG_VERSION")),
                column![
                    body("Protect your computer from malicious mods. The game itself, saved worlds and session token are not protected."),
                    small("BUR4KBEY · MIT   /   Bricolage Grotesque & JetBrains Mono · OFL   /   Lucide · ISC").color(SOFT),
                    divider(), heading("Release verification · SHA-256"),
                    checksum(self.integrity.app_ok, self.integrity.app.clone()),
                    checksum(self.integrity.plugin_ok, self.integrity.plugin.clone()),
                    checksum(matches!(self.prism.installed, Installed::Current | Installed::Copied), match &self.prism.script_sha {
                        Some(sha) => format!("Sandbox script · {sha}"),
                        None => "Sandbox script · not installed".into(),
                    }),
                    small("Compare SHA256SUMS with the signed release attestation before trusting an installation. A local match alone does not prove who built it.").color(MUTED),
                    self.place(small_act(None, "GitHub · BUR4KBEY", theme::secondary, Some(Message::OpenLink(integrity::REPO))), false),
                    self.place(small_act(None, "Release files & attestation", theme::secondary, Some(Message::OpenLink(integrity::RELEASE))), false)
                ].spacing(S16).into(),
                vec![act(None, "Done", theme::secondary, Some(Message::CloseDialog))],
                window,
            ),
            Dialog::Review { origin, plan, error } => self.review_dialog(origin, plan, error, window),
            Dialog::Result { error } => self.result_dialog(error.as_deref(), window),
            Dialog::Reset => self.frame_dialog(
                RED,
                CAUTION,
                "Reset the settings file?".to_owned(),
                body(format!(
                    "This clears the saved access of all packs, including any you locked down. They go back to the default: worlds kept, network, sound and microphone on. The original file is kept as {}.broken-<date>.",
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
                        small("If one of them was renamed, its choices are lost: the renamed instance has the default access.")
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

    /// Show exactly which files will change before writing anything.
    fn review_dialog<'a>(
        &'a self,
        origin: &'a Origin,
        plan: &'a crate::prism::Plan,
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
        for change in &plan.changes {
            let file = self.tilde(&change.file);
            let mut facts =
                column![strong(&change.title), tip(mono(middle(&file, mono_fits(width - S16))).color(MUTED), file)]
                    .spacing(S4);
            if change.id != ChangeId::Script {
                facts = facts
                    .push(mono(format!("Now   {}", self.short(&change.old))).color(SOFT))
                    .push(mono(format!("Next  {}", self.short(&change.new))).color(ACCENT));
            } else {
                facts = facts.push(small(format!("Now {}; after: {}.", change.old, change.new)).color(SOFT));
            }
            if !change.effect.is_empty() {
                facts = facts.push(small(self.short(&change.effect)).color(AMBER));
            }
            if !change.affects.is_empty() {
                let names = change.affects.join(", ");
                facts = facts.push(small(format!("Applies to: {names}")).color(SOFT));
            }
            for (key, value) in &change.copied {
                facts = facts.push(mono(format!("{key}={value}")).color(SOFT));
            }
            list = list.push(divider()).push(facts);
        }
        if let Some(reason) = self.blocked_reason() {
            list = list.push(notice(AMBER, CAUTION, reason));
        }
        let packs = |verb: &str, count: usize, folder: Option<&String>| match folder.and_then(|f| self.instance(f)) {
            Some(i) if count == 1 => format!("{verb} {}?", i.name),
            _ => format!("{verb} {count} pack{}?", if count == 1 { "" } else { "s" }),
        };
        let (heading_text, confirm) = match origin {
            Origin::Disable(folders) => {
                (packs("Turn off the sandbox for", folders.len(), folders.first()), "Turn off the sandbox")
            }
            Origin::Protect(folders) => (packs("Protect", folders.len(), folders.first()), "Protect"),
            Origin::Exposed => (packs("Protect", self.prism.exposed(), None), "Protect"),
            Origin::Default => ("Use the sandbox for new packs?".to_owned(), "Use the sandbox"),
            Origin::Flags(_) => ("Move launch flags into the app?".to_owned(), "Move flags"),
            Origin::Script if self.prism.installed == Installed::Missing => {
                ("Install the sandbox script?".to_owned(), "Install script")
            }
            Origin::Script => ("Update the sandbox script?".to_owned(), "Update script"),
            Origin::All => ("Set up the sandbox?".to_owned(), "Set up"),
        };
        let (color, symbol, style): (_, _, Style) = if matches!(origin, Origin::Disable(_)) {
            (RED, theme::SHIELD_OFF, theme::danger)
        } else {
            (MINT, theme::SHIELD, theme::primary)
        };
        let ready = self.blocked.is_none().then_some(Message::Confirm);
        self.frame_dialog(
            color,
            symbol,
            heading_text,
            list.into(),
            vec![act(None, "Cancel", theme::secondary, Some(Message::CloseDialog)), act(None, confirm, style, ready)],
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
        if changed > 0 && !report.undone {
            list = list.push(notice(
                MUTED,
                theme::INFO,
                "Takes effect at each instance's next launch. Each changed Prism file also has a one-time backup ending in .prism-sandbox.bak.".to_owned(),
            ));
        }
        let mut buttons = Vec::new();
        if !report.undo.is_empty() {
            if let Some(reason) = self.blocked_reason() {
                list = list.push(notice(AMBER, CAUTION, reason));
            }
            buttons.push(act(Some(theme::UNDO), "Undo", theme::quiet, self.blocked.is_none().then_some(Message::Undo)));
        }
        buttons.push(act(None, "Done", theme::secondary, Some(Message::CloseDialog)));
        self.frame_dialog(color, symbol, heading_text, list.into(), buttons, window)
    }
}
