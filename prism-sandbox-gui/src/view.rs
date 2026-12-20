//! Instance library, access editor and Prism change review.

use iced::widget::{
    button, canvas, center, checkbox, column, container, mouse_area, opaque, responsive, row, scrollable, space, stack,
    text, text_input, tooltip,
};
use iced::{Center, Color, Element, Fill, Padding, Shrink, Size, Theme};

use crate::landscape::Landscape;
use crate::prism::{Blocked, ChangeId, Guard, Installed, Instance, Outcome, Wrap};
use crate::theme::{
    self, ACCENT, AMBER, BADGE, CAUTION, ICON, ICON_BADGE, ICON_HEADER, ICON_SMALL, KNOB, LIST_ROW, MINT, MUTED, RED,
    S4, S8, S12, S16, S24, S32, SMALL_BADGE, SOFT, SWITCH, body, caption, display, heading, icon, mono, small, strong,
    title,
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

/// Global setup or a blocking issue, never an instance permission.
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
            Mode::Narrow => self.list(size, mode, status.or(error), fine),
            Mode::Wide | Mode::Medium => {
                let list = if mode == Mode::Wide { theme::LIST_WIDE } else { theme::LIST_MEDIUM };
                row![
                    self.list(Size::new(list, size.height), mode, status, fine),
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
        if mode == Mode::Wide { S32 } else { S16 }
    }

    fn zoom_controls(&self) -> Element<'_, Message> {
        let control = |label: String, step, hint: &str| {
            let button = small_act(None, label, theme::quiet, Some(Message::Zoom(step)));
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

    fn list(&self, size: Size, mode: Mode, status: Option<Banner>, fine: bool) -> Element<'_, Message> {
        let width = size.width;
        let inner = width - 2.0 * S16;
        let instances = &self.prism.instances;
        let brand = row![icon(theme::SHIELD, ICON_HEADER, ACCENT), title("Prism Sandbox")].align_y(Center).spacing(S12);
        let mut pane = column![container(brand).padding([S8, S4])].spacing(S16);
        if instances.is_empty() {
            return container(pane.push(space::vertical()).push(self.zoom_controls()))
                .width(width)
                .height(Fill)
                .padding(S16)
                .style(theme::list_pane)
                .into();
        }

        let search = text_input("Find an instance", &self.search)
            .id(crate::SEARCH)
            .on_input(Message::Search)
            .on_submit_maybe(self.selected.clone().map(Message::Select))
            .icon(theme::search_icon())
            .padding([S8, S12])
            .size(theme::BODY_SIZE)
            .style(theme::input);
        self.focusable(&Some(Message::FocusSearch), false);
        // Keep the input at the same widget path when the clear button appears.
        let mut search = row![search].spacing(S4).align_y(Center);
        if !self.search.is_empty() {
            let clear = button(glyph(theme::CLOSE, ICON)).on_press(Message::ClearQuery).padding(S8).style(theme::quiet);
            search = search.push(clear);
        }
        let mut filters = row![].spacing(S4);
        for (filter, label) in [(Filter::All, "All"), (Filter::Online, "Online"), (Filter::Exposed, "No sandbox")] {
            let count = instances.iter().filter(|i| self.matches_filter(i, filter)).count();
            let message = Some(Message::Filter(filter));
            let focused = self.focusable(&message, false);
            let mut item = row![caption(label)].spacing(S4).align_y(Center);
            if inner >= 280.0 && instances.len() < 100 {
                item = item.push(small(count.to_string()));
            }
            filters = filters.push(
                button(container(item).center_x(Fill))
                    .width(iced::Length::FillPortion(label.len() as u16 + 4))
                    .padding([S8, 0.0])
                    .style(theme::ring(theme::choice(self.filter == filter, false), focused))
                    .on_press_maybe(message),
            );
        }

        let visible = self.visible();
        let mut list = column![].spacing(S4);
        for instance in &visible {
            let (status, color, symbol) = match &instance.guard {
                Guard::Exposed(_) => ("Not sandboxed", RED, theme::SHIELD_OFF),
                Guard::Unreadable(_) => ("Can't be read", RED, CAUTION),
                _ if self.locked.is_some() => ("Settings error", RED, theme::FAILED),
                _ if self.plan.script_required => ("Script required", AMBER, CAUTION),
                _ => {
                    let access = match self.granted(instance).flags() {
                        [false, false, false] => "No permissions",
                        [true, false, false] => "Saves",
                        [false, false, true] => "Audio",
                        [true, false, true] => "Saves · Audio",
                        [false, true, false] => "Online",
                        [true, true, false] => "Saves · Online",
                        [false, true, true] => "Online · Audio",
                        [true, true, true] => "Saves · Online · Audio",
                    };
                    let symbol = if instance.hooks || instance.flags != Options::default() {
                        CAUTION
                    } else {
                        theme::SHIELD_CHECK
                    };
                    (access, MUTED, symbol)
                }
            };
            let selected = mode != Mode::Narrow && self.selected.as_ref() == Some(&instance.folder);
            let text_width = inner - 2.0 * S12 - BADGE - 2.0 * S12 - ICON;
            let content = row![
                canvas(Landscape(&instance.folder)).width(BADGE).height(BADGE),
                column![
                    strong(ellipsize(&instance.name, fits(text_width, theme::BODY_SIZE)))
                        .color(theme::TEXT)
                        .wrapping(text::Wrapping::None),
                    small(status).color(color).wrapping(text::Wrapping::None)
                ]
                .spacing(S4)
                .clip(true)
                .width(Fill),
                icon(
                    symbol,
                    ICON,
                    if symbol == CAUTION {
                        AMBER
                    } else if symbol == theme::SHIELD_CHECK {
                        MINT
                    } else {
                        RED
                    }
                ),
            ]
            .spacing(S12)
            .align_y(Center);
            let select = Some(Message::Select(instance.folder.clone()));
            let focused = self.focusable(&select, false);
            let item = button(container(content).height(Fill).align_y(Center))
                .on_press_maybe(select)
                .width(Fill)
                .height(LIST_ROW)
                .padding([0.0, S12])
                .style(theme::ring(theme::choice(selected, false), focused));
            list = list.push(tip(item, format!("{} · {}", instance.name, instance.folder)));
        }
        if visible.is_empty() {
            let clear = self
                .place(small_act(None, "Clear search and filter", theme::secondary, Some(Message::ClearSearch)), true);
            list = list.push(column![body("No matching instances").color(MUTED), clear].spacing(S12));
        }
        let mut footer = column![divider()].spacing(S12);
        if let Some(summary) = status {
            if summary.in_list {
                let line = row![icon(summary.symbol, ICON, summary.color), strong(summary.title).color(summary.color)]
                    .spacing(S8)
                    .align_y(Center);
                footer = footer.push(tip(line, summary.detail));
                for action in summary.buttons {
                    footer = footer.push(self.place(Act { style: theme::secondary, ..action }, true));
                }
            } else {
                footer = footer.push(self.banner_view(summary, inner));
            }
        } else if fine {
            footer = footer.push(
                row![
                    icon(theme::SHIELD_CHECK, ICON, MINT),
                    strong(format!("All {} sandboxed", instances.len())).color(MINT)
                ]
                .spacing(S8)
                .align_y(Center),
            );
        }
        if self.last.is_some() {
            footer = footer.push(self.place(
                small_act(Some(theme::UNDO), "Last change to Prism", theme::quiet, Some(Message::ShowLast)),
                true,
            ));
        }
        footer = footer.push(self.zoom_controls());
        pane = pane.push(search).push(filters);
        let scroll = |items| scrollable(items).direction(theme::scrollbar()).style(theme::scroll).height(Fill);
        let pane = if mode == Mode::Narrow || size.height < 450.0 {
            column![scroll(pane.push(footer).push(list))]
        } else {
            pane.push(scroll(list)).push(footer)
        };
        container(pane).width(width).height(Fill).padding(S16).style(theme::list_pane).into()
    }

    fn content(&self, width: f32, mode: Mode, banner: Option<Banner>) -> Element<'_, Message> {
        let pad = Self::pad(mode);
        let inner = (width - 2.0 * pad).min(theme::CONTENT_MAX);
        let mut pane = column![];
        if mode == Mode::Narrow && !self.prism.instances.is_empty() {
            let back = self.place(small_act(Some(theme::BACK), "Back", theme::quiet, Some(Message::Back)), false);
            pane = pane.push(container(back).padding(S8));
        }
        let mut page = column![].spacing(S16);
        if let Some(banner) = banner {
            page = page.push(
                container(container(self.banner_view(banner, inner)).max_width(inner))
                    .center_x(Fill)
                    .padding([S16, pad]),
            );
        }
        if let Some(instance) = self.selected() {
            page = page.push(self.page(instance, inner, pad));
        } else {
            page = page.push(self.empty());
        }
        pane = pane.push(scrollable(page).direction(theme::scrollbar()).style(theme::scroll).height(Fill));
        if let Some(bar) = &self.change_bar {
            let message = middle(&bar.text, 2 * fits(inner - 112.0, theme::BODY_SIZE));
            let mut line =
                row![icon(theme::CHECK, ICON, MINT), body(message).color(SOFT).width(Fill)].spacing(S8).align_y(Center);
            if bar.undo.is_some() {
                line = line.push(self.place(
                    small_act(Some(theme::UNDO), "Undo", theme::secondary, Some(Message::UndoPermission)),
                    false,
                ));
            }
            pane = pane.push(
                container(container(line).max_width(inner)).center_x(Fill).padding([S12, pad]).style(theme::change_bar),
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
            let detail =
                then("Use the sandbox by default for new instances. You’ll review the files before anything changes.");
            banner(ACCENT, theme::SHIELD, "Set up Prism Sandbox".to_owned(), detail, review())
        } else if exposed > 0 {
            let title = format!("{exposed} of {total} not sandboxed");
            let detail = then("Mods in these instances can reach everything you can.");
            status(RED, theme::SHIELD_OFF, title, detail, review())
        } else if count > 1 || default_pending {
            status(
                AMBER,
                CAUTION,
                "Review Prism setup".into(),
                then("Check the default command and sandbox script."),
                review(),
            )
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

    fn page<'a>(&'a self, instance: &'a Instance, width: f32, pad: f32) -> Element<'a, Message> {
        let (color, symbol, status) = match &instance.guard {
            Guard::Exposed(_) => (RED, theme::SHIELD_OFF, "Not sandboxed"),
            Guard::Unreadable(_) => (RED, CAUTION, "Can't be read"),
            _ if self.locked.is_some() => (RED, theme::FAILED, "Settings error"),
            _ if self.plan.script_required => (AMBER, CAUTION, "Script required"),
            _ if self.prism.installed != Installed::Current => (AMBER, CAUTION, "Check sandbox version"),
            _ => (MINT, theme::SHIELD_CHECK, "Sandboxed"),
        };
        let name_width = (width * 0.6).max(220.0);
        let name = ellipsize(&instance.name, fits(name_width, theme::DISPLAY_SIZE) * 2 - 4);
        let lines = 2.0 * theme::DISPLAY_SIZE * theme::DISPLAY_LINE;
        let name = container(display(name).wrapping(text::Wrapping::WordOrGlyph)).max_height(lines + 1.0).clip(true);
        let mut identity = column![
            row![icon(symbol, ICON, color), strong(status).color(color)].spacing(S8).align_y(Center),
            tip(name, instance.name.clone()),
        ]
        .spacing(S8)
        .width(name_width);
        if !instance.meta.is_empty() {
            identity = identity.push(body(format!("Minecraft {}", instance.meta)).color(SOFT));
        }
        let height = if instance.name.chars().count() > fits(name_width, theme::DISPLAY_SIZE) { 184.0 } else { 148.0 };
        let backdrop = canvas(Landscape(&instance.folder)).width(Fill).height(height);
        let header = stack![
            backdrop,
            container(container(identity).width(width)).center_x(Fill).center_y(height).padding([0.0, pad])
        ];
        let sandboxed = matches!(instance.guard, Guard::Global | Guard::Own);
        let mut page = column![].spacing(S24);
        if let Some(message) = &self.notice {
            page = page.push(notice(AMBER, CAUTION, self.short(message)));
        }
        if instance.hooks {
            page = page.push(notice(AMBER, CAUTION, "This pack runs custom commands outside the sandbox. Check Settings → Custom commands in Prism before launch.".into()));
        }
        if self.locked.is_none() && sandboxed {
            if self.plan.script_required {
                page = page.push(notice(AMBER, CAUTION, "Install the sandbox script from the instance list before launching. You can choose permissions now.".into()));
            }
            if instance.flags != Options::default() {
                let text = format!(
                    "{} controls some permissions. Move them here to unlock all profiles.",
                    Self::whose(instance)
                );
                let origin = if instance.own { Origin::Instance(instance.folder.clone()) } else { Origin::All };
                let mut message = column![notice(AMBER, CAUTION, text)].spacing(S8);
                if !self.plan.changes.is_empty() {
                    message = message.push(self.place(
                        small_act(None, "Move into the app…", theme::secondary, Some(Message::Review(origin))),
                        false,
                    ));
                }
                page = page.push(message);
            }
            page = page.push(self.profiles(instance, width));
            let mut rows = column![];
            for index in 0..3 {
                if index > 0 {
                    rows = rows.push(divider());
                }
                rows = rows.push(self.permission(instance, index, width));
            }
            let mut access = row![title("Mod permissions")].align_y(Center);
            if width >= 440.0 {
                access = access.push(space::horizontal()).push(small("Saves automatically · Next launch").color(MUTED));
            }
            page = page.push(column![access, container(rows).padding(1).style(theme::card)].spacing(S12));
            page = page.push(
                row![
                    icon(theme::LOCK, ICON, MINT),
                    column![
                        strong("Always blocked"),
                        small(ALWAYS_SEALED.join("  ·  ")).color(SOFT),
                        small("Game and mod settings persist even when worlds don’t.").color(MUTED)
                    ]
                    .spacing(S4)
                    .width(Fill)
                ]
                .spacing(S12),
            );
        } else if let Guard::Exposed(why) = &instance.guard {
            let mut warning = column![
                title("Mods have your full access"),
                body("A mod can read your files, use your network and change other instances.").color(SOFT),
                notice(RED, CAUTION, self.short(why))
            ]
            .spacing(S12);
            if self.locked.is_none() {
                if self.prism.configured && !self.plan.for_instance(&instance.folder).is_empty() {
                    let action = self.review_button(
                        "Sandbox this instance…".to_owned(),
                        Origin::Instance(instance.folder.clone()),
                        theme::primary,
                    );
                    warning = warning.push(self.place(action, false));
                }
                page = page.push(container(warning).padding(S24).style(theme::banner(RED)).width(Fill));
                let mut preview = column![heading("After sandboxing")].spacing(S16);
                for (p, on) in PERMISSIONS.iter().zip(self.settings(&instance.folder).flags()) {
                    preview = preview.push(
                        row![
                            icon(p.glyph, ICON, MUTED),
                            body(p.title).width(Fill),
                            strong(if on { "Allowed" } else { "Blocked" }).color(if on { ACCENT } else { MUTED })
                        ]
                        .spacing(S12)
                        .align_y(Center),
                    );
                }
                page = page.push(container(preview).width(Fill).padding(S24).style(theme::card));
            } else {
                page = page.push(warning);
            }
        } else if let Guard::Unreadable(why) = &instance.guard {
            page = page.push(
                column![
                    title("Check this instance before launching"),
                    body(self.short(why)).color(SOFT),
                    mono(format!("instances/{}/instance.cfg", instance.folder)).color(AMBER),
                    body("Check the file permissions and return here to refresh.").color(SOFT)
                ]
                .spacing(S12),
            );
        }
        let details =
            self.place(small_act(Some(theme::INFO), "Details", theme::secondary, Some(Message::Details)), false);
        let mut actions = row![details].align_y(Center);
        if sandboxed && self.locked.is_none() {
            let disable = small_act(
                Some(theme::SHIELD_OFF),
                "Disable sandboxing…",
                theme::quiet,
                (!matches!(self.blocked, Some(Blocked::Path(_))))
                    .then(|| Message::Review(Origin::Disable(instance.folder.clone()))),
            );
            actions = actions.push(space::horizontal()).push(self.place(disable, false));
        }
        page = page.push(divider()).push(actions);
        let page = container(container(page).width(width)).padding([S24, pad]).center_x(Fill);
        column![header, page].into()
    }

    fn profiles<'a>(&'a self, instance: &Instance, width: f32) -> Element<'a, Message> {
        let granted = self.granted(instance);
        let mut label = row![title("Play profile")].spacing(S12).align_y(Center);
        if !PRESETS.iter().any(|(_, options)| *options == granted) {
            label = label.push(caption("Custom").color(ACCENT));
        }
        let compact = width < theme::PRESETS_SPLIT;
        let profiles = PRESETS.iter().zip(["No permissions", "Saves + audio", "All permissions"]).map(
            |(&(name, options), detail)| {
                let selected = options == granted;
                let allowed = options.or(instance.flags) == options;
                let message = allowed.then_some(Message::Preset(options));
                let focused = self.focusable(&message, false);
                let mut line = row![strong(name)].align_y(Center).spacing(S8);
                if selected {
                    line = line.push(space::horizontal()).push(icon(theme::CHECK, ICON, ACCENT));
                }
                if !allowed {
                    line = line.push(icon(theme::LOCK, ICON_SMALL, MUTED));
                }
                let description = small(detail).color(if allowed { SOFT } else { theme::DISABLED });
                let content: Element<'_, Message> = if compact {
                    row![line.width(Fill), description].align_y(Center).into()
                } else {
                    column![line, description].spacing(S4).into()
                };
                button(content)
                    .on_press_maybe(message)
                    .width(Fill)
                    .padding(if compact { S8 } else { S12 })
                    .style(theme::ring(theme::choice(selected, true), focused))
                    .into()
            },
        );
        let controls: Element<'_, Message> =
            if compact { column(profiles).spacing(S4).into() } else { row(profiles).spacing(S12).into() };
        column![label, controls].spacing(S12).into()
    }

    fn permission<'a>(&'a self, instance: &Instance, index: usize, width: f32) -> Element<'a, Message> {
        let p = &PERMISSIONS[index];
        let (on, forced) = (self.granted(instance).flags()[index], instance.flags.flags()[index]);
        let amount = self.switches[index].interpolate(0.0, 1.0, self.now);
        let mut line = row![].spacing(S12).align_y(Center);
        if width >= 440.0 {
            line = line.push(badge([ACCENT, theme::AMBER, MINT][index], p.glyph));
        }
        let words =
            column![heading(p.title), small(if on { p.open } else { p.sealed }).color(SOFT)].spacing(S4).width(Fill);
        line = line.push(words);
        if forced {
            line = line.push(icon(theme::LOCK, ICON, AMBER));
        } else if width >= 540.0 {
            line = line.push(caption(if on { "Allowed" } else { "Blocked" }).color(if on { ACCENT } else { MUTED }));
        }
        let message = (!forced).then_some(Message::Toggle(index));
        let focused = self.focusable(&message, false);
        button(line.push(switch(amount, !forced)))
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
        let line = |label: &'a str, value: String| -> Element<'a, Message> {
            column![caption(label).color(MUTED), tip(mono(middle(&value, mono_fits(width))).color(SOFT), value)]
                .spacing(S4)
                .into()
        };
        let mut details = column![
            heading(&instance.name),
            line("Instance folder", format!("instances/{}", instance.folder)),
            line("Settings file", self.tilde(&self.config_path)),
            self.place(small_act(Some(theme::COPY), "Copy path", theme::secondary, Some(Message::CopyPath)), false),
            line("Sandbox script", self.tilde(&self.prism.wrapper)),
            column![caption("Launch command").color(MUTED), body(command).color(SOFT)].spacing(S4),
        ]
        .spacing(S16);
        let unused = self.unused().len();
        if unused == 0 || self.locked.is_some() {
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
                    body("Try another name or change the filter.").color(MUTED)
                ]
                .spacing(S12)
                .align_x(Center),
            )
            .center_x(Fill)
            .padding(S32)
            .into();
        }
        let folder = self.tilde(&self.home.join(".local/share/PrismLauncher/instances"));
        let mut empty = column![
            canvas(Landscape("home")).width(Fill).height(148),
            display("No instances yet"),
            body("Create or import a pack in Prism Launcher. It’ll appear here when you return.").color(SOFT),
            mono(folder).color(MUTED),
        ]
        .spacing(S16);
        if self.last.is_some() {
            empty = empty
                .push(self.place(act(None, "Last change to Prism", theme::secondary, Some(Message::ShowLast)), false));
        }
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
            Dialog::Details => {
                let width = theme::DIALOG_MAX.min(window.width - 2.0 * S16) - 2.0 * S24;
                let content = match self.selected() {
                    Some(instance) => self.details(instance, width),
                    None => body("This instance is no longer available.").into(),
                };
                self.frame_dialog(ACCENT, theme::INFO, "Instance details".into(), content,
                    vec![act(None, "Done", theme::secondary, Some(Message::CloseDialog))], window)
            }
            Dialog::Review { plan, ticked, error } => self.review_dialog(plan, ticked, error, window),
            Dialog::Result { error } => self.result_dialog(error.as_deref(), window),
            Dialog::Reset => self.frame_dialog(
                RED,
                CAUTION,
                "Reset the settings file?".to_owned(),
                body(format!(
                    "This clears saved permissions for all packs. Existing worlds stay on disk, but sandboxed games start with temporary worlds, no network and no audio unless a launch command grants access. The original file is kept as {}.broken-<date>.",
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

    /// Show exactly which files will change before writing anything.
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
            if locked {
                facts = facts.push(notice(MUTED, theme::LOCK, "Needed by the commands you ticked.".to_owned()));
            }
            let left = if disabling { 0.0 } else { S32 };
            list = list
                .push(divider())
                .push(column![tick, container(facts).padding(Padding { left, ..Padding::ZERO })].spacing(S8));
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
            if let Some(reason) = self.blocked_reason() {
                list = list.push(notice(AMBER, CAUTION, reason));
            }
            buttons.push(act(Some(theme::UNDO), "Undo", theme::quiet, self.blocked.is_none().then_some(Message::Undo)));
        }
        buttons.push(act(None, "Done", theme::secondary, Some(Message::CloseDialog)));
        self.frame_dialog(color, symbol, heading_text, list.into(), buttons, window)
    }
}
