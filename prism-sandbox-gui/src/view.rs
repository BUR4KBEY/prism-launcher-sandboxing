//! What the window shows. Every colour, size and spacing comes from `theme`.
//! Breakpoints follow DESIGN.md §6 and are decided here, from the window size.

use iced::widget::{
    Button, button, canvas, center, column, container, mouse_area, opaque, responsive, row, scrollable, space, stack,
    text, text_input, tooltip,
};
use iced::{Center, Color, Element, Fill, Padding, Shrink, Size, Theme};

use crate::prism::{Guard, Installed, Instance, Outcome, Refusal, Step, Wrap};
use crate::seal::{Logo, Seal};
use crate::theme::{
    self, AMBER, BADGE, CAUTION, ICON, ICON_BADGE, ICON_HEADER, ICON_SMALL, KNOB, LIST_ROW, MINT, MUTED, PILL, RED, S4,
    S8, S12, S16, S24, SEAL, SEAL_SMALL, SMALL_BADGE, SOFT, SWITCH, body, caption, display, heading, icon, mono, small,
    strong, title,
};
use crate::{ALWAYS_SEALED, App, Filter, Message, Options, PERMISSIONS, PRESETS};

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

/// A button: optional 16 icon, then a verb and its object. 36 high.
pub fn action<'a>(symbol: Option<char>, label: impl text::IntoFragment<'a>, style: Style) -> Button<'a, Message> {
    let mut content = row![].spacing(S8).align_y(Center);
    if let Some(symbol) = symbol {
        content = content.push(glyph(symbol, ICON));
    }
    button(content.push(strong(label))).padding([S8, S16]).style(style)
}

/// 28 high: Back, Undo and actions inside a row.
pub fn small_action<'a>(symbol: Option<char>, label: impl text::IntoFragment<'a>, style: Style) -> Button<'a, Message> {
    action(symbol, label, style).padding([S4, S12])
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
    (width / (size * 0.5)).max(1.0) as usize
}

fn mono_fits(width: f32) -> usize {
    (width / (12.0 * theme::MONO_ADVANCE)).max(1.0) as usize
}

fn tip<'a>(content: impl Into<Element<'a, Message>>, full: String) -> Element<'a, Message> {
    tooltip(content, container(small(full)).padding(S8).style(theme::tooltip), tooltip::Position::Bottom).into()
}

/// A segmented control. Each item: label, count, selected, message.
/// Stacked when `stacked`, one row otherwise.
fn segmented<'a>(items: Vec<(&'a str, Option<usize>, bool, Option<Message>)>, stacked: bool) -> Element<'a, Message> {
    let segments = items.into_iter().map(|(label, count, selected, message)| {
        let mut content = row![strong(label).wrapping(text::Wrapping::None)].spacing(S8).align_y(Center);
        let mut chars = label.len();
        if let Some(count) = count {
            content = content.push(mono(count.to_string()).color(MUTED));
            chars += 2 + count.to_string().len();
        }
        let width = if stacked { Fill } else { iced::Length::FillPortion(chars as u16 + 4) };
        button(container(content).center_x(Fill))
            .on_press_maybe(message)
            .width(width)
            .padding([S4, S8])
            .style(theme::segment(selected))
            .into()
    });
    let segments: Element<'a, Message> = if stacked { column(segments).into() } else { row(segments).into() };
    container(segments).padding(1).style(theme::segments).into()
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
struct Banner<'a> {
    color: Color,
    symbol: char,
    title: String,
    detail: String,
    buttons: Vec<Button<'a, Message>>,
}

impl<'a> Banner<'a> {
    /// Text and buttons side by side when `width` allows, else buttons under the text.
    fn view(self, width: f32) -> Element<'a, Message> {
        let text = column![heading(self.title), small(self.detail).color(SOFT)].spacing(S4).width(Fill);
        let content: Element<'a, Message> = if width >= theme::BANNER_SPLIT {
            let buttons = row(self.buttons.into_iter().map(Element::from)).spacing(S8).align_y(Center);
            row![badge(self.color, self.symbol), text, buttons].spacing(S16).align_y(Center).into()
        } else {
            let buttons = column(self.buttons.into_iter().map(|button| button.width(Fill).into())).spacing(S8);
            column![row![badge(self.color, self.symbol), text].spacing(S12), buttons].spacing(S12).into()
        };
        container(content).padding(S16).width(Fill).style(theme::banner(self.color)).into()
    }
}

impl App {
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
        let mode = match size.width {
            width if width >= theme::WIDE => Mode::Wide,
            width if width >= theme::MEDIUM => Mode::Medium,
            _ => Mode::Narrow,
        };
        let base: Element<'_, Message> = match mode {
            Mode::Narrow if self.page_open || self.prism.instances.is_empty() => self.content(size.width, mode),
            Mode::Narrow => self.list(size.width, mode),
            Mode::Wide | Mode::Medium => {
                let list = if mode == Mode::Wide { theme::LIST_WIDE } else { theme::LIST_MEDIUM };
                row![
                    self.list(list, mode),
                    container(space()).width(1).height(Fill).style(theme::rule),
                    self.content(size.width - list - 1.0, mode)
                ]
                .into()
            }
        };
        let base = container(base).width(Fill).height(Fill).style(theme::window);
        match &self.dialog {
            Some(result) => {
                let scrim = center(opaque(self.dialog(result, size))).style(theme::scrim);
                stack![base, opaque(mouse_area(scrim).on_press(Message::CloseDialog))].into()
            }
            None => base.into(),
        }
    }

    fn pad(mode: Mode) -> f32 {
        if mode == Mode::Wide { S24 } else { S16 }
    }

    /// The instance list pane, `width` wide.
    fn list(&self, width: f32, mode: Mode) -> Element<'_, Message> {
        let inner = width - 2.0 * S16;
        let instances = &self.prism.instances;
        let fine = self.banner().is_none();
        let tagline: Element<'_, Message> = if fine && !instances.is_empty() {
            let line = match instances.len() {
                1 => "Launches through the sandbox".to_owned(),
                total => format!("All {total} launch through the sandbox"),
            };
            row![icon(theme::SHIELD_CHECK, ICON_SMALL, MINT), small(line).color(MINT)].spacing(S8).into()
        } else {
            small("Sealed unless you open it").color(MUTED).into()
        };
        let brand = row![canvas(Logo).width(BADGE).height(BADGE), column![title("Prism Sandbox"), tagline].spacing(S4)]
            .spacing(S12)
            .align_y(Center);
        let mut pane = column![brand].spacing(S16);
        if mode == Mode::Narrow
            && let Some(banner) = self.banner()
        {
            pane = pane.push(banner.view(inner));
        }
        if instances.is_empty() {
            return container(pane).width(width).height(Fill).padding(S16).style(theme::list_pane).into();
        }

        let search = text_input("Search instances", &self.search)
            .on_input(Message::Search)
            .icon(theme::search_icon())
            .padding([S8, S12])
            .size(theme::BODY_SIZE)
            .style(theme::input);

        let is_open = |instance: &&Instance| self.granted(instance) != Options::default();
        let is_exposed = |instance: &&Instance| matches!(instance.guard, Guard::Exposed(_));
        let filters = segmented(
            [
                (Filter::All, "All", instances.len()),
                (Filter::Open, "Open", instances.iter().filter(is_open).count()),
                (Filter::Exposed, "No sandbox", instances.iter().filter(is_exposed).count()),
            ]
            .into_iter()
            .map(|(filter, label, count)| (label, Some(count), self.filter == filter, Some(Message::Filter(filter))))
            .collect(),
            inner < theme::LIST_WIDE - 2.0 * S16,
        );

        let needle = self.search.to_lowercase();
        let mut list = column![].spacing(S4);
        let mut shown = 0;
        for instance in instances.iter().filter(|instance| {
            let matches =
                instance.name.to_lowercase().contains(&needle) || instance.folder.to_lowercase().contains(&needle);
            matches
                && match self.filter {
                    Filter::All => true,
                    Filter::Open => is_open(instance),
                    Filter::Exposed => is_exposed(instance),
                }
        }) {
            shown += 1;
            let granted = self.granted(instance);
            // A broken settings file stops every launch, so it outranks the sandbox state.
            let sandboxed = !is_exposed(&instance) && self.locked.is_none();
            let open: Vec<_> =
                PERMISSIONS.iter().zip(granted.flags()).filter(|(_, on)| *on).map(|(p, _)| p.short).collect();
            let (status, color) = match (sandboxed, open.is_empty()) {
                (false, _) if self.locked.is_some() => ("Won't start".to_owned(), RED),
                (false, _) => ("Not sandboxed".to_owned(), RED),
                (true, true) => ("Sealed".to_owned(), MINT),
                (true, false) => (format!("{} open", open.join(" + ")), AMBER),
            };
            let selected = mode != Mode::Narrow && self.selected.as_ref() == Some(&instance.folder);
            let marker = if sandboxed { 0.0 } else { SMALL_BADGE + S12 };
            let text_width = inner - 2.0 * S12 - SEAL_SMALL - S12 - marker;
            let mut content = row![
                canvas(Seal::small(granted.flags().map(f32::from), sandboxed)).width(SEAL_SMALL).height(SEAL_SMALL),
                column![
                    strong(ellipsize(&instance.name, fits(text_width, theme::BODY_SIZE)))
                        .wrapping(text::Wrapping::None),
                    small(status).color(color).wrapping(text::Wrapping::None)
                ]
                .spacing(S4)
                .clip(true)
                .width(Fill),
            ]
            .spacing(S12)
            .align_y(Center);
            if !sandboxed {
                content = content.push(small_badge(RED, theme::SHIELD_OFF));
            }
            let row = button(container(content).height(Fill).align_y(Center))
                .on_press(Message::Select(instance.folder.clone()))
                .width(Fill)
                .height(LIST_ROW)
                .padding([0.0, S12])
                .style(theme::list_row(selected));
            list = list.push(tip(row, instance.name.clone()));
        }
        if shown == 0 {
            list = list.push(container(small("Nothing matches.").color(MUTED)).padding([S12, S12]));
        }

        let pane = pane
            .push(search)
            .push(filters)
            .push(scrollable(list).direction(theme::scrollbar()).style(theme::scroll).height(Fill));
        container(pane).width(width).height(Fill).padding(S16).style(theme::list_pane).into()
    }

    /// The content pane: one pinned banner, then the page in one scroll region.
    fn content(&self, width: f32, mode: Mode) -> Element<'_, Message> {
        let pad = Self::pad(mode);
        let inner = (width - 2.0 * pad).min(theme::CONTENT_MAX);
        let mut pinned = column![].spacing(S16).max_width(theme::CONTENT_MAX);
        let back = mode == Mode::Narrow && !self.prism.instances.is_empty();
        if back {
            pinned = pinned.push(small_action(Some(theme::BACK), "Back", theme::quiet).on_press(Message::Back));
        }
        let banner = self.banner();
        let has_pinned = back || banner.is_some();
        if let Some(banner) = banner {
            pinned = pinned.push(banner.view(inner));
        }
        let pinned =
            container(pinned).padding(Padding { bottom: if has_pinned { S16 } else { 0.0 }, ..Padding::new(pad) });
        let page = match self.selected() {
            Some(instance) => self.page(instance, inner),
            None => return column![pinned, self.empty()].into(),
        };
        let page = container(container(page).max_width(theme::CONTENT_MAX))
            .padding(Padding { top: if has_pinned { 0.0 } else { pad }, ..Padding::new(pad) });
        column![pinned.height(Shrink), scrollable(page).direction(theme::scrollbar()).style(theme::scroll).height(Fill)]
            .into()
    }

    /// The one banner, by priority. None when everything is fine.
    fn banner(&self) -> Option<Banner<'_>> {
        let prism = &self.prism;
        let (total, exposed) = (prism.instances.len(), prism.exposed());
        let wrapper = self.tilde(&prism.wrapper);
        let how = "Apply installs the wrapper and sets it as the wrapper command in Prism. Close Prism first.";
        let style: Style = if prism.needs_apply() { theme::primary } else { theme::secondary };
        let apply = || vec![action(None, "Apply to Prism", style).on_press(Message::Apply)];
        let banner = |color, symbol, title: String, detail: String, buttons| {
            Some(Banner { color, symbol, title, detail, buttons })
        };
        if let Some(error) = &prism.error {
            banner(RED, CAUTION, "Prism's files can't be read".to_owned(), self.short(error), vec![])
        } else if let Some(problem) = &self.locked {
            banner(
                RED,
                theme::BROKEN_FILE,
                "The settings file is broken, so no instance will start".to_owned(),
                format!(
                    "{} Nothing is changed until it is fixed. Edit it by hand, or move it aside to start again with everything sealed.",
                    self.short(problem)
                ),
                vec![action(None, "Move it aside", theme::secondary).on_press(Message::MoveAside)],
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
                vec![action(None, "Try again", theme::secondary).on_press(Message::Retry)],
            )
        } else if exposed > 0 && exposed == total || total == 0 && prism.global != Wrap::Sandbox(Options::default()) {
            banner(RED, theme::SHIELD_OFF, "Prism isn't using the sandbox yet".to_owned(), how.to_owned(), apply())
        } else if exposed > 0 {
            let title = format!("{exposed} of {total} instances launch without the sandbox");
            banner(RED, theme::SHIELD_OFF, title, how.to_owned(), apply())
        } else if prism.installed == Installed::Missing {
            let detail = format!("Instances won't start until it is at {wrapper}. Apply installs it.");
            banner(AMBER, CAUTION, "The wrapper isn't installed".to_owned(), detail, apply())
        } else if prism.installed == Installed::Outdated {
            let detail = format!("{wrapper} differs from this app's version. Apply replaces it.");
            banner(AMBER, CAUTION, "The installed wrapper is out of date".to_owned(), detail, apply())
        } else if prism.needs_apply() {
            let detail = "Apply moves them into this app, so the switches below show everything that is open.";
            banner(AMBER, CAUTION, "Some wrapper commands carry extra flags".to_owned(), detail.to_owned(), apply())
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
            (None, Guard::Exposed(why)) => (
                "Not sandboxed",
                format!("{why} A mod in this instance can reach everything you can: your home folder, SSH keys and browser profiles. Apply to Prism fixes it."),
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
        }
        container(card).padding(S16).width(Fill).style(theme::card).into()
    }

    /// An instance's page, laid out for a content pane `width` wide.
    fn page<'a>(&'a self, instance: &'a Instance, width: f32) -> Element<'a, Message> {
        let granted = self.granted(instance);
        let locked = self.locked.is_some();
        let amounts = self.switches.each_ref().map(|switch| switch.interpolate(0.0, 1.0, self.now));
        let open = granted.flags().into_iter().filter(|on| *on).count();
        let sandboxed = !locked && !matches!(instance.guard, Guard::Exposed(_));

        let (color, symbol, status) = match &instance.guard {
            _ if locked => (RED, theme::SHIELD_OFF, "Won't start"),
            Guard::Global => (MINT, theme::SHIELD_CHECK, "Sandboxed by Prism's wrapper command"),
            Guard::Own => (MINT, theme::SHIELD_CHECK, "Sandboxed by its own wrapper command"),
            Guard::Exposed(_) => (RED, theme::SHIELD_OFF, "Not sandboxed"),
        };
        let meta =
            if instance.meta.is_empty() { "Minecraft version unknown".to_owned() } else { instance.meta.clone() };
        // Two lines of the name at most, then an ellipsis.
        let name_width = width - SEAL - S16;
        let name = ellipsize(&instance.name, fits(name_width, 28.0) * 2 - 6);
        let name = container(display(name)).max_height(2.0 * 28.0 * 1.15 + 1.0).clip(true);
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
        }
        let seal = canvas(Seal::small(amounts, sandboxed)).width(SEAL).height(SEAL);
        let header = row![seal, heading_column].spacing(S16);

        let mut page = column![header].spacing(S24);
        let mut notices = Vec::new();
        if let Some(message) = &self.notice {
            notices.push(notice(AMBER, CAUTION, self.short(message)));
        }
        if sandboxed && instance.flags != Options::default() {
            let flags: Vec<_> =
                PERMISSIONS.iter().zip(instance.flags.flags()).filter(|(_, on)| *on).map(|(p, _)| p.flag).collect();
            notices.push(notice(
                AMBER,
                CAUTION,
                format!(
                    "Its wrapper command passes {}. That stays open whatever you choose here, until you apply to Prism.",
                    flags.join(" ")
                ),
            ));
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

        let presets = segmented(
            PRESETS
                .iter()
                .map(|(name, _, _, options)| (*name, None, granted == *options, Some(Message::Preset(*options))))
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
                    small(format!("Kept open by {} in its wrapper command.", permission.flag)).color(SOFT).width(Fill)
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
        button(content)
            .on_press_maybe((!forced).then_some(Message::Toggle(index)))
            .width(Fill)
            .padding(S16)
            .style(theme::permission_row)
            .into()
    }

    /// Paths and the instance's command, in mono, cut in the middle to fit.
    fn details<'a>(&'a self, instance: &'a Instance, width: f32) -> Element<'a, Message> {
        let command = match &instance.guard {
            Guard::Own => "Its own command runs the sandbox".to_owned(),
            Guard::Global => "Uses Prism's default command".to_owned(),
            Guard::Exposed(why) => why.clone(),
        };
        let label_width = theme::DETAIL_LABEL;
        let line = |label: &'a str, value: String| -> Element<'a, Message> {
            let shown = middle(&value, mono_fits(width - label_width));
            row![small(label).color(MUTED).width(label_width), tip(mono(shown).color(SOFT), value)].into()
        };
        column![
            caption("Details").color(MUTED),
            line("Settings file", self.tilde(&self.config_path)),
            line("Sandbox script", self.tilde(&self.prism.wrapper)),
            line("Folder", format!("instances/{}", instance.folder)),
            row![small("Command").color(MUTED).width(label_width), small(command).color(SOFT).width(Fill)],
        ]
        .spacing(S4)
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
        color: Color,
        symbol: char,
        heading_text: String,
        content: Element<'a, Message>,
        buttons: Vec<Button<'a, Message>>,
        window: Size,
    ) -> Element<'a, Message> {
        let width = theme::DIALOG_MAX.min(window.width - 2.0 * S16);
        let height = window.height - 2.0 * S16;
        let header =
            row![icon(symbol, ICON_HEADER, color), title(heading_text).width(Fill)].spacing(S12).align_y(Center);
        let narrow = width - 2.0 * S24 < 2.0 * theme::TEXT_MIN;
        let buttons: Element<'a, Message> = if narrow {
            column(buttons.into_iter().rev().map(|button| button.width(Fill).into())).spacing(S8).into()
        } else {
            row![space::horizontal()].extend(buttons.into_iter().map(Element::from)).spacing(S8).into()
        };
        // Header, buttons and padding are pinned; the body gets what is left.
        let pinned =
            2.0 * S24 + 2.0 * ICON_HEADER + 2.0 * S16 + if narrow { 3.0 * theme::BUTTON } else { theme::BUTTON };
        let content = container(scrollable(content).direction(theme::scrollbar()).style(theme::scroll))
            .max_height((height - pinned).max(theme::TEXT_MIN));
        container(column![header, content, buttons].spacing(S16))
            .width(width)
            .max_height(height)
            .padding(S24)
            .style(theme::dialog(color))
            .into()
    }

    fn dialog<'a>(&'a self, result: &'a Result<Vec<Step>, Refusal>, window: Size) -> Element<'a, Message> {
        match result {
            Err(refusal) => Self::frame_dialog(
                AMBER,
                CAUTION,
                refusal.title.to_owned(),
                column![
                    body(self.short(&refusal.detail)).color(SOFT),
                    small("Nothing in Prism was changed.").color(SOFT),
                ]
                .spacing(S8)
                .into(),
                vec![
                    action(None, "Close", theme::secondary).on_press(Message::CloseDialog),
                    action(None, "Try again", theme::primary).on_press(Message::Apply),
                ],
                window,
            ),
            Ok(steps) => {
                let count = |outcome| steps.iter().filter(|step| step.outcome == outcome).count();
                let (changed, failed) = (count(Outcome::Changed), count(Outcome::Failed));
                let (color, symbol, heading_text) = match (failed, changed) {
                    (0, 0) => (MINT, theme::DONE, "Already applied"),
                    (0, _) => (MINT, theme::DONE, "Prism now runs the sandbox"),
                    _ => (RED, theme::FAILED, "Applied, with problems"),
                };
                let summary = format!(
                    "{changed} changed, {} already right, {} using Prism's command{}",
                    count(Outcome::Unchanged),
                    count(Outcome::Inherits),
                    if failed > 0 { format!(", {failed} failed") } else { String::new() }
                );
                let mut list = column![small(summary).color(SOFT)].spacing(S12);
                for step in steps {
                    let (step_color, step_glyph) = match step.outcome {
                        Outcome::Changed => (MINT, theme::ARROW),
                        Outcome::Unchanged | Outcome::Inherits => (MUTED, theme::CHECK),
                        Outcome::Failed => (RED, theme::FAILED),
                    };
                    list = list.push(
                        row![
                            small_badge(step_color, step_glyph),
                            column![strong(&step.what), small(self.short(&step.detail)).color(SOFT)]
                                .spacing(S4)
                                .width(Fill),
                        ]
                        .spacing(S12)
                        .align_y(Center),
                    );
                }
                if changed > 0 {
                    list = list.push(
                        small("Each Prism file that changed has a one-time backup beside it, ending in .prism-sandbox.bak.")
                            .color(SOFT),
                    );
                }
                Self::frame_dialog(
                    color,
                    symbol,
                    heading_text.to_owned(),
                    list.into(),
                    vec![action(None, "Done", theme::secondary).on_press(Message::CloseDialog)],
                    window,
                )
            }
        }
    }
}
