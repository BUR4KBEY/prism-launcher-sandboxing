//! What the window shows. Every colour, size and spacing comes from `theme`.

use iced::widget::{
    Button, button, canvas, center, column, container, mouse_area, opaque, row, scrollable, space, stack, text,
    text_input, tooltip,
};
use iced::{Center, Color, Element, Fill, Padding, Theme};

use crate::prism::{Guard, Installed, Instance, Outcome, Refusal, Step, Wrap};
use crate::seal::Seal;
use crate::theme::{
    self, AMBER, BADGE, CAUTION, ICON, ICON_BADGE, ICON_HEADER, ICON_SMALL, KNOB, MINT, MUTED, PILL, RED, S4, S8, S12,
    S16, S24, SEAL, SEAL_SMALL, SMALL_BADGE, SOFT, SWITCH, body, caption, display, heading, icon, mono, small, strong,
    title,
};
use crate::{ALWAYS_SEALED, App, Failure, Filter, Message, Options, PERMISSIONS, PRESETS};

type Style = fn(&Theme, button::Status) -> button::Style;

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

/// 28 high, for rows and dialogs' secondary actions.
pub fn small_action<'a>(symbol: Option<char>, label: impl text::IntoFragment<'a>, style: Style) -> Button<'a, Message> {
    action(symbol, label, style).padding([S4, S12])
}

/// A segmented control. Each item: label, count, selected, message.
fn segmented<'a>(items: Vec<(&'a str, Option<usize>, bool, Option<Message>)>) -> Element<'a, Message> {
    let segments = items.into_iter().map(|(label, count, selected, message)| {
        let mut content = row![strong(label)].spacing(S8).align_y(Center);
        if let Some(count) = count {
            content = content.push(mono(count.to_string()).color(MUTED));
        }
        button(container(content).center_x(Fill))
            .on_press_maybe(message)
            .width(Fill)
            .padding([S4, S12])
            .style(theme::segment(selected))
            .into()
    });
    container(row(segments)).padding(1).style(theme::segments).into()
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

/// Banner: badge, title, one sentence, at most one primary and one quiet button.
fn banner<'a>(
    color: Color,
    symbol: char,
    title: String,
    detail: String,
    buttons: Vec<Button<'a, Message>>,
) -> Element<'a, Message> {
    let buttons = row(buttons.into_iter().map(Element::from)).spacing(S8).align_y(Center);
    container(
        row![badge(color, symbol), column![heading(title), small(detail).color(SOFT)].spacing(S4).width(Fill), buttons]
            .spacing(S16)
            .align_y(Center),
    )
    .padding(S16)
    .width(Fill)
    .style(theme::banner(color))
    .into()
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
        let detail = match self.selected() {
            Some(instance) => scrollable(self.detail(instance)).style(theme::scroll).height(Fill).into(),
            None => self.empty(),
        };
        let mut stage = column![self.link_bar()].spacing(S16).max_width(1180).padding([S24, S24]);
        if let Some(problem) = &self.locked {
            stage = stage.push(self.broken(problem));
        }
        if let Some(failure) = &self.failure {
            stage = stage.push(self.unsaved(failure));
        }
        let stage = container(stage.push(detail).push(self.footer())).center_x(Fill).height(Fill).style(theme::window);
        let base = row![self.sidebar(), container(space()).width(1).height(Fill).style(theme::rule), stage];
        match &self.dialog {
            Some(result) => {
                let scrim = center(opaque(self.dialog(result))).style(theme::scrim);
                stack![base, opaque(mouse_area(scrim).on_press(Message::CloseDialog))].into()
            }
            None => base.into(),
        }
    }

    fn sidebar(&self) -> Element<'_, Message> {
        let brand = row![
            canvas(Seal::small([0.0; 3], true)).width(SEAL).height(SEAL),
            column![title("Prism Sandbox"), small("Sealed unless you open it").color(MUTED)].spacing(S4),
        ]
        .spacing(S12)
        .align_y(Center);

        let search = text_input("Search instances", &self.search)
            .on_input(Message::Search)
            .icon(theme::search_icon())
            .padding([S8, S12])
            .size(theme::BODY_SIZE)
            .style(theme::input);

        let instances = &self.prism.instances;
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
            let selected = self.selected.as_ref() == Some(&instance.folder);
            let mut content = row![
                canvas(Seal::small(granted.flags().map(f32::from), sandboxed)).width(SEAL_SMALL).height(SEAL_SMALL),
                column![strong(&instance.name).wrapping(text::Wrapping::None), small(status).color(color)]
                    .spacing(S4)
                    .clip(true)
                    .width(Fill),
            ]
            .spacing(S12)
            .align_y(Center);
            if !sandboxed {
                content = content.push(small_badge(RED, theme::SHIELD_OFF));
            }
            let row = button(content)
                .on_press(Message::Select(instance.folder.clone()))
                .width(Fill)
                .padding([S8, S12])
                .style(theme::list_row(selected));
            list = list.push(tooltip(
                row,
                container(small(&instance.name)).padding(S8).style(theme::tooltip),
                tooltip::Position::Bottom,
            ));
        }
        if shown == 0 && !instances.is_empty() {
            list = list.push(container(small("Nothing matches.").color(MUTED)).padding([S12, S12]));
        }

        container(column![brand, search, filters, scrollable(list).style(theme::scroll).height(Fill)].spacing(S16))
            .width(292)
            .height(Fill)
            .padding(S16)
            .style(theme::list_pane)
            .into()
    }

    /// Whether Prism runs the sandbox at all, and the one button that makes it.
    fn link_bar(&self) -> Element<'_, Message> {
        let prism = &self.prism;
        let (total, exposed) = (prism.instances.len(), prism.exposed());
        let wrapper = self.tilde(&prism.wrapper);
        let how = "Apply installs the wrapper and sets it as the wrapper command in Prism. Close Prism first.";
        let (color, symbol, title, detail) = if let Some(error) = &prism.error {
            (RED, CAUTION, "Prism's files can't be read".to_owned(), self.short(error))
        } else if exposed > 0 && exposed == total || total == 0 && prism.global != Wrap::Sandbox(Options::default()) {
            (RED, theme::SHIELD_OFF, "Prism isn't using the sandbox yet".to_owned(), how.to_owned())
        } else if exposed > 0 {
            let title = format!("{exposed} of {total} instances launch without the sandbox");
            (RED, theme::SHIELD_OFF, title, how.to_owned())
        } else if prism.installed == Installed::Missing {
            let detail = format!("Instances won't start until it is at {wrapper}. Apply installs it.");
            (AMBER, CAUTION, "The wrapper isn't installed".to_owned(), detail)
        } else if prism.installed == Installed::Outdated {
            let detail = format!("{wrapper} differs from this app's version. Apply replaces it.");
            (AMBER, CAUTION, "The installed wrapper is out of date".to_owned(), detail)
        } else if prism.needs_apply() {
            let detail = "Apply moves them into this app, so the switches below show everything that is open.";
            (AMBER, CAUTION, "Some wrapper commands carry extra flags".to_owned(), detail.to_owned())
        } else {
            let title = match total {
                1 => "The instance launches through the sandbox".to_owned(),
                _ => format!("All {total} instances launch through the sandbox"),
            };
            (MINT, theme::SHIELD_CHECK, title, format!("Prism runs {wrapper} around every game."))
        };
        let style: Style = if prism.needs_apply() { theme::primary } else { theme::secondary };
        banner(color, symbol, title, detail, vec![action(None, "Apply to Prism", style).on_press(Message::Apply)])
    }

    fn broken<'a>(&'a self, problem: &'a str) -> Element<'a, Message> {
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
    }

    fn unsaved<'a>(&'a self, failure: &'a Failure) -> Element<'a, Message> {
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

    fn detail<'a>(&'a self, instance: &'a Instance) -> Element<'a, Message> {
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
        let meta = if instance.meta.is_empty() {
            format!("instances/{}", instance.folder)
        } else {
            format!("{} · instances/{}", instance.meta, instance.folder)
        };
        let mut heading_column = column![display(&instance.name), mono(meta).color(MUTED), pill(color, symbol, status)]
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
        if !sandboxed {
            return column![header, self.blocked(instance)].spacing(S24).into();
        }

        let mut notices = Vec::new();
        if instance.flags != Options::default() {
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

        let presets = segmented(
            PRESETS
                .iter()
                .map(|(name, _, _, options)| (*name, None, granted == *options, Some(Message::Preset(*options))))
                .collect(),
        );

        let rows = column((0..3).map(|index| {
            let (permission, amount) = (&PERMISSIONS[index], amounts[index]);
            let (on, forced) = (granted.flags()[index], instance.flags.flags()[index]);
            let state_color = if on { AMBER } else { MINT };
            let (state, now) = if on { ("Open", permission.open) } else { ("Sealed", permission.sealed) };
            let risk = format!("{} {}", if on { "A mod can" } else { "Once open, a mod can" }, permission.risk);
            let mut text = column![
                row![heading(permission.title), caption(state).color(state_color)].spacing(S8).align_y(Center),
                body(now).color(SOFT),
                row![icon(CAUTION, ICON_SMALL, if on { AMBER } else { MUTED }), small(risk).color(SOFT).width(Fill)]
                    .spacing(S8),
            ]
            .spacing(S4)
            .width(Fill);
            if forced {
                text = text.push(
                    row![
                        icon(theme::LOCK, ICON_SMALL, MUTED),
                        small(format!("Kept open by {} in its wrapper command.", permission.flag))
                            .color(SOFT)
                            .width(Fill)
                    ]
                    .spacing(S8),
                );
            }
            button(
                row![
                    badge(if forced { state_color.scale_alpha(theme::DIM) } else { state_color }, permission.glyph),
                    text,
                    switch(amount, !forced)
                ]
                .spacing(S16)
                .align_y(Center),
            )
            .on_press_maybe((!forced).then_some(Message::Toggle(index)))
            .width(Fill)
            .padding(S16)
            .style(theme::permission_row)
            .into()
        }))
        .spacing(S8);

        let always = row![
            icon(theme::LOCK, ICON_SMALL, MINT),
            small(format!("Always sealed: {}", ALWAYS_SEALED.join(" · "))).color(SOFT).width(Fill)
        ]
        .spacing(S8);

        let mut page = column![header].spacing(S24);
        if !notices.is_empty() {
            page = page.push(column(notices).spacing(S8));
        }
        page.push(column![caption("Start from a preset").color(MUTED), presets].spacing(S8))
            .push(column![caption("Or open one thing at a time").color(MUTED), rows].spacing(S8))
            .push(always)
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
            .max_width(460),
        )
        .into()
    }

    fn footer(&self) -> Element<'_, Message> {
        let status = match (&self.notice, &self.locked, &self.failure) {
            (Some(notice), _, _) => row![icon(CAUTION, ICON_SMALL, AMBER), small(self.short(notice)).color(SOFT)],
            (None, None, None) => row![
                icon(theme::CHECK, ICON_SMALL, MINT),
                small("Saved as you go. Changes apply the next time an instance launches.").color(SOFT)
            ],
            _ => row![],
        };
        row![status.spacing(S8).align_y(Center), space::horizontal(), mono(self.tilde(&self.config_path)).color(MUTED)]
            .align_y(Center)
            .into()
    }

    fn dialog<'a>(&'a self, result: &'a Result<Vec<Step>, Refusal>) -> Element<'a, Message> {
        let (color, body_element): (_, Element<'_, Message>) = match result {
            Err(refusal) => (
                AMBER,
                column![
                    icon(CAUTION, ICON_HEADER, AMBER),
                    title(refusal.title),
                    body(self.short(&refusal.detail)).color(SOFT),
                    small("Nothing in Prism was changed.").color(SOFT),
                    row![
                        space::horizontal(),
                        action(None, "Close", theme::secondary).on_press(Message::CloseDialog),
                        action(None, "Try again", theme::primary).on_press(Message::Apply),
                    ]
                    .spacing(S8),
                ]
                .spacing(S16)
                .into(),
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
                let mut list = column![].spacing(S12);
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
                let mut content = column![
                    icon(symbol, ICON_HEADER, color),
                    title(heading_text),
                    small(summary).color(SOFT),
                    container(scrollable(list).style(theme::scroll)).max_height(300),
                ]
                .spacing(S16);
                if changed > 0 {
                    content = content.push(
                        small("Each Prism file that changed has a one-time backup beside it, ending in .prism-sandbox.bak.")
                            .color(SOFT),
                    );
                }
                let done = action(None, "Done", theme::secondary).on_press(Message::CloseDialog);
                (color, content.push(row![space::horizontal(), done]).into())
            }
        };
        container(body_element).width(560).padding(S24).style(theme::dialog(color)).into()
    }
}
