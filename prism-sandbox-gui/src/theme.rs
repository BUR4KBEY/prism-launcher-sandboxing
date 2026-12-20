//! Every colour, size, spacing and component style of the app, as set in
//! `DESIGN.md` §1–5. `main.rs` uses these names and no raw values.
//!
//! Mint, amber and red mean state: sealed, opened on purpose, not sandboxed.
//! Selection and hover are neutral.

use iced::font::{Family, Weight};
use iced::widget::{button, checkbox, container, scrollable, text, text_input};
use iced::{Border, Color, Font, Theme, color, theme};

pub const FONTS: [&[u8]; 5] = [
    include_bytes!("../fonts/BricolageGrotesque-Regular.ttf"),
    include_bytes!("../fonts/BricolageGrotesque-SemiBold.ttf"),
    include_bytes!("../fonts/BricolageGrotesque-ExtraBold.ttf"),
    include_bytes!("../fonts/JetBrainsMono-Medium.ttf"),
    include_bytes!("../fonts/Lucide-subset.ttf"),
];

pub const REGULAR: Font = Font::with_name("Bricolage Grotesque");
pub const SEMIBOLD: Font = Font { weight: Weight::Semibold, ..REGULAR };
pub const EXTRABOLD: Font = Font { weight: Weight::ExtraBold, ..REGULAR };
pub const MONO: Font = Font { family: Family::Name("JetBrains Mono"), weight: Weight::Medium, ..Font::DEFAULT };
pub const ICONS: Font = Font::with_name("lucide");

// §1 Colour.
pub const INK: Color = color!(0x080b0e);
pub const PANEL: Color = color!(0x0c1115);
pub const CARD: Color = color!(0x12191e);
pub const RAISED: Color = color!(0x19232a);
/// Hairlines and card edges. Decoration only.
pub const LINE: Color = color!(0x22303a);
/// The border of anything you can click or type in.
pub const EDGE: Color = color!(0x5b6f7c);
pub const TEXT: Color = color!(0xe9f1f0);
pub const SOFT: Color = color!(0x9eadb3);
pub const MUTED: Color = color!(0x7f9099);
pub const DISABLED: Color = color!(0x62737c);
/// Safe: sandboxed, sealed, done.
pub const MINT: Color = color!(0x4fe3b0);
/// Caution: access the user opened, or something to review.
pub const AMBER: Color = color!(0xffb454);
/// Danger: not sandboxed, failed, will not start.
pub const RED: Color = color!(0xff6b6b);
pub const ON_MINT: Color = color!(0x04231a);
pub const ON_AMBER: Color = color!(0x1c1204);

const TINT_FILL: f32 = 0.12;
const TINT_EDGE: f32 = 0.35;
/// What is left of a state colour inside a disabled control.
pub const DIM: f32 = 0.40;

// §2 Spacing, radius, size.
pub const S4: f32 = 4.0;
pub const S8: f32 = 8.0;
pub const S12: f32 = 12.0;
pub const S16: f32 = 16.0;
pub const S24: f32 = 24.0;
pub const S32: f32 = 32.0;

pub const R_CONTROL: f32 = 12.0;
pub const R_CARD: f32 = 16.0;
pub const R_DIALOG: f32 = 20.0;
pub const R_PILL: f32 = 999.0;

pub const BUTTON: f32 = 36.0;
pub const SMALL_BUTTON: f32 = 28.0;
pub const LIST_ROW: f32 = 52.0;
pub const SWITCH: (f32, f32) = (44.0, 24.0);
pub const KNOB: f32 = 18.0;
pub const PILL: f32 = 24.0;
pub const BADGE: f32 = 36.0;
pub const SMALL_BADGE: f32 = 24.0;

// §6 Layout. Breakpoints on the window width, then on the content width.
pub const WIDE: f32 = 960.0;
pub const MEDIUM: f32 = 720.0;
pub const LIST_WIDE: f32 = 280.0;
pub const LIST_MEDIUM: f32 = 240.0;
pub const CONTENT_MAX: f32 = 880.0;
pub const DIALOG_MAX: f32 = 560.0;
pub const BANNER_SPLIT: f32 = 560.0;
pub const PRESETS_SPLIT: f32 = 480.0;
/// A text block is never narrower than this; the row becomes a column instead.
pub const TEXT_MIN: f32 = 160.0;
pub const DETAIL_LABEL: f32 = 120.0;

// §4 Icons and seals.
pub const ICON_SMALL: f32 = 14.0;
pub const ICON: f32 = 16.0;
pub const ICON_BADGE: f32 = 20.0;
pub const ICON_HEADER: f32 = 28.0;
pub const SEAL_SMALL: f32 = 28.0;
pub const SEAL: f32 = 40.0;

// Glyphs from the bundled Lucide subset. One meaning each.
pub const SHIELD: char = '\u{e158}';
pub const SHIELD_CHECK: char = '\u{e1ff}';
pub const SHIELD_OFF: char = '\u{e15a}';
pub const LOCK: char = '\u{e10b}';
pub const LOCK_OPEN: char = '\u{e10c}';
pub const SAVES: char = '\u{e0ed}';
pub const NETWORK: char = '\u{e0e8}';
pub const AUDIO: char = '\u{e1ab}';
pub const SEARCH: char = '\u{e151}';
pub const CHECK: char = '\u{e06c}';
pub const CLOSE: char = '\u{e1b2}';
pub const CAUTION: char = '\u{e193}';
pub const USER: char = '\u{e19f}';
pub const USERS: char = '\u{e1a4}';
pub const DONE: char = '\u{e226}';
pub const FAILED: char = '\u{e084}';
pub const ARROW: char = '\u{e049}';
pub const BACK: char = '\u{e048}';
pub const BROKEN_FILE: char = '\u{e319}';
pub const UNDO: char = '\u{e2a1}';
pub const COPY: char = '\u{e09e}';
pub const INFO: char = '\u{e0f9}';
pub const EXPAND: char = '\u{e06f}';
pub const COLLAPSE: char = '\u{e06d}';
/// In the order of the three permissions.
pub const PERMISSION_GLYPHS: [char; 3] = [SAVES, NETWORK, AUDIO];

pub fn theme() -> Theme {
    Theme::custom(
        "Prism Sandbox",
        theme::Palette { background: INK, text: TEXT, primary: MINT, success: MINT, warning: AMBER, danger: RED },
    )
}

// §3 Type: five roles.
fn role<'a>(content: impl text::IntoFragment<'a>, font: Font, size: f32, line: f32) -> text::Text<'a> {
    text(content).font(font).size(size).line_height(line)
}

pub const BODY_SIZE: f32 = 14.0;

/// Instance name, empty-state title.
pub fn display<'a>(content: impl text::IntoFragment<'a>) -> text::Text<'a> {
    role(content, EXTRABOLD, 28.0, 1.15)
}

/// App name, dialog title.
pub fn title<'a>(content: impl text::IntoFragment<'a>) -> text::Text<'a> {
    role(content, EXTRABOLD, 20.0, 1.2)
}

/// Banner title, permission name.
pub fn heading<'a>(content: impl text::IntoFragment<'a>) -> text::Text<'a> {
    role(content, SEMIBOLD, 16.0, 1.3)
}

pub fn body<'a>(content: impl text::IntoFragment<'a>) -> text::Text<'a> {
    role(content, REGULAR, BODY_SIZE, 1.4)
}

/// Names and button labels.
pub fn strong<'a>(content: impl text::IntoFragment<'a>) -> text::Text<'a> {
    role(content, SEMIBOLD, BODY_SIZE, 1.4)
}

/// Status, captions, hints.
pub fn small<'a>(content: impl text::IntoFragment<'a>) -> text::Text<'a> {
    role(content, REGULAR, 12.0, 1.35)
}

/// Section captions and pill text.
pub fn caption<'a>(content: impl text::IntoFragment<'a>) -> text::Text<'a> {
    role(content, SEMIBOLD, 12.0, 1.35)
}

/// Paths, commands, flags and counts.
pub fn mono<'a>(content: impl text::IntoFragment<'a>) -> text::Text<'a> {
    role(content, MONO, 12.0, 1.35)
}

/// Average advance of a JetBrains Mono glyph, in em.
pub const MONO_ADVANCE: f32 = 0.6;

pub fn icon<'a>(glyph: char, size: f32, color: Color) -> text::Text<'a> {
    text(glyph).font(ICONS).size(size).color(color).line_height(1.0)
}

pub fn mix(from: Color, to: Color, amount: f32) -> Color {
    let blend = |a: f32, b: f32| a + (b - a) * amount;
    Color { r: blend(from.r, to.r), g: blend(from.g, to.g), b: blend(from.b, to.b), a: blend(from.a, to.a) }
}

fn outline(color: Color, radius: f32) -> Border {
    Border { color, width: 1.0, radius: radius.into() }
}

// §5 Surfaces.

pub fn window(_: &Theme) -> container::Style {
    container::Style { background: Some(INK.into()), text_color: Some(TEXT), ..Default::default() }
}

pub fn list_pane(_: &Theme) -> container::Style {
    container::Style {
        background: Some(PANEL.into()),
        border: Border { color: LINE, width: 0.0, radius: 0.0.into() },
        ..Default::default()
    }
}

pub fn rule(_: &Theme) -> container::Style {
    container::Style { background: Some(LINE.into()), ..Default::default() }
}

pub fn card(_: &Theme) -> container::Style {
    container::Style { background: Some(CARD.into()), border: outline(LINE, R_CARD), ..Default::default() }
}

/// Banner: tinted with its state colour.
pub fn banner(color: Color) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: Some(color.scale_alpha(TINT_FILL).into()),
        border: outline(color.scale_alpha(TINT_EDGE), R_CARD),
        ..Default::default()
    }
}

/// Static status only. Never clickable.
pub fn pill(color: Color) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: Some(color.scale_alpha(TINT_FILL).into()),
        border: outline(color.scale_alpha(TINT_EDGE), R_PILL),
        text_color: Some(color),
        ..Default::default()
    }
}

/// 36×36 badge, radius 12.
pub fn badge(color: Color) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: Some(color.scale_alpha(TINT_FILL).into()),
        border: outline(color.scale_alpha(TINT_EDGE), R_CONTROL),
        ..Default::default()
    }
}

/// 24×24 circle for rows in a list.
pub fn small_badge(color: Color) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: Some(color.scale_alpha(TINT_FILL).into()),
        border: outline(color.scale_alpha(TINT_EDGE), R_PILL),
        ..Default::default()
    }
}

pub fn scrim(_: &Theme) -> container::Style {
    container::Style { background: Some(INK.scale_alpha(0.72).into()), ..Default::default() }
}

/// The border carries the outcome's state colour. No shadow: under the software
/// renderer a shadow left stale dark patches when the dialog redrew.
pub fn dialog(color: Color) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: Some(CARD.into()),
        border: outline(color.scale_alpha(TINT_EDGE), R_DIALOG),
        text_color: Some(TEXT),
        ..Default::default()
    }
}

/// Segmented control container: one outline around its segments.
pub fn segments(_: &Theme) -> container::Style {
    container::Style { border: outline(EDGE, R_CONTROL), ..Default::default() }
}

/// The line at the bottom of the content pane after a change saved by itself.
pub fn change_bar(_: &Theme) -> container::Style {
    container::Style {
        background: Some(PANEL.into()),
        border: Border { color: LINE, width: 1.0, radius: 0.0.into() },
        ..Default::default()
    }
}

pub fn tooltip(_: &Theme) -> container::Style {
    container::Style {
        background: Some(RAISED.into()),
        border: outline(EDGE, R_CONTROL),
        text_color: Some(TEXT),
        ..Default::default()
    }
}

/// Adds the keyboard focus ring to a button style: a 2px mint border on the
/// control's own edge, so focus never moves the layout.
pub fn ring<'a>(
    style: impl Fn(&Theme, button::Status) -> button::Style + 'a,
    focused: bool,
) -> impl Fn(&Theme, button::Status) -> button::Style + 'a {
    move |theme, status| {
        let mut style = style(theme, status);
        if focused {
            style.border.color = MINT;
            style.border.width = 2.0;
        }
        style
    }
}

// §5 Buttons. Hover one step up, pressed one step down, disabled flat.

fn disabled_button(radius: f32) -> button::Style {
    button::Style {
        background: Some(CARD.into()),
        border: outline(LINE, radius),
        text_color: DISABLED,
        ..Default::default()
    }
}

/// The one action that finishes the task.
pub fn primary(_: &Theme, status: button::Status) -> button::Style {
    let fill = match status {
        button::Status::Disabled => return disabled_button(R_CONTROL),
        button::Status::Hovered => mix(MINT, Color::WHITE, TINT_FILL),
        button::Status::Pressed => mix(MINT, INK, TINT_FILL),
        button::Status::Active => MINT,
    };
    button::Style {
        background: Some(fill.into()),
        border: Border { radius: R_CONTROL.into(), ..Default::default() },
        text_color: ON_MINT,
        ..Default::default()
    }
}

/// Everything else, including Close and Done.
pub fn secondary(_: &Theme, status: button::Status) -> button::Style {
    let fill = match status {
        button::Status::Disabled => return disabled_button(R_CONTROL),
        button::Status::Hovered => RAISED,
        button::Status::Pressed => PANEL,
        button::Status::Active => CARD,
    };
    button::Style {
        background: Some(fill.into()),
        border: outline(EDGE, R_CONTROL),
        text_color: TEXT,
        ..Default::default()
    }
}

/// Removes protection or discards data. Always opens a confirm dialog.
pub fn danger(_: &Theme, status: button::Status) -> button::Style {
    let fill = match status {
        button::Status::Disabled => return disabled_button(R_CONTROL),
        button::Status::Hovered => Some(RED.scale_alpha(TINT_FILL).into()),
        button::Status::Pressed => Some(PANEL.into()),
        button::Status::Active => None,
    };
    button::Style {
        background: fill,
        border: outline(RED.scale_alpha(TINT_EDGE), R_CONTROL),
        text_color: RED,
        ..Default::default()
    }
}

/// Undo, Back, Details.
pub fn quiet(_: &Theme, status: button::Status) -> button::Style {
    let (fill, text_color) = match status {
        button::Status::Disabled => (None, DISABLED),
        button::Status::Hovered => (Some(RAISED.into()), TEXT),
        button::Status::Pressed => (Some(CARD.into()), TEXT),
        button::Status::Active => (None, SOFT),
    };
    button::Style {
        background: fill,
        border: Border { radius: R_CONTROL.into(), ..Default::default() },
        text_color,
        ..Default::default()
    }
}

/// A segment of a segmented control. Selected is neutral, never a state colour.
pub fn segment(selected: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let (fill, text_color) = match (status, selected) {
            (button::Status::Disabled, _) => (None, DISABLED),
            (_, true) => (Some(RAISED), TEXT),
            (button::Status::Hovered, false) => (Some(CARD), TEXT),
            (button::Status::Pressed, false) => (Some(PANEL), TEXT),
            (button::Status::Active, false) => (None, SOFT),
        };
        button::Style {
            background: fill.map(Into::into),
            border: Border { radius: (R_CONTROL - 1.0).into(), ..Default::default() },
            text_color,
            ..Default::default()
        }
    }
}

/// An instance in the list.
pub fn list_row(selected: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let fill = match (status, selected) {
            (_, true) => Some(RAISED),
            (button::Status::Hovered, false) => Some(CARD),
            (button::Status::Pressed, false) => Some(PANEL),
            _ => None,
        };
        button::Style {
            background: fill.map(Into::into),
            border: outline(if selected { EDGE } else { Color::TRANSPARENT }, R_CONTROL),
            text_color: TEXT,
            ..Default::default()
        }
    }
}

/// A permission row: the whole row toggles its switch.
pub fn permission_row(_: &Theme, status: button::Status) -> button::Style {
    let fill = match status {
        button::Status::Hovered => RAISED,
        button::Status::Pressed => PANEL,
        button::Status::Active | button::Status::Disabled => CARD,
    };
    button::Style {
        background: Some(fill.into()),
        border: outline(LINE, R_CARD),
        text_color: if status == button::Status::Disabled { DISABLED } else { TEXT },
        ..Default::default()
    }
}

/// Switch track, `amount` of the way to on. On means more access, so on is amber.
pub fn track(amount: f32, enabled: bool) -> impl Fn(&Theme) -> container::Style {
    move |_| {
        let alpha = if enabled { 1.0 } else { DIM };
        container::Style {
            background: Some(mix(RAISED, AMBER, amount).scale_alpha(alpha).into()),
            border: outline(EDGE.scale_alpha(alpha * (1.0 - amount)), R_PILL),
            ..Default::default()
        }
    }
}

pub fn knob(amount: f32, enabled: bool) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: Some(mix(SOFT, ON_AMBER, amount).scale_alpha(if enabled { 1.0 } else { DIM }).into()),
        border: Border { radius: R_PILL.into(), ..Default::default() },
        ..Default::default()
    }
}

/// A checkbox. With keyboard focus its box gets the mint ring.
pub fn tick(focused: bool) -> impl Fn(&Theme, checkbox::Status) -> checkbox::Style {
    move |theme, status| {
        let mut style = tick_style(theme, status);
        if focused {
            style.border.color = MINT;
            style.border.width = 2.0;
        }
        style
    }
}

fn tick_style(_: &Theme, status: checkbox::Status) -> checkbox::Style {
    let (checked, hovered, disabled) = match status {
        checkbox::Status::Active { is_checked } => (is_checked, false, false),
        checkbox::Status::Hovered { is_checked } => (is_checked, true, false),
        checkbox::Status::Disabled { is_checked } => (is_checked, false, true),
    };
    let fill = match (checked, disabled) {
        (true, false) => MINT,
        (true, true) => MINT.scale_alpha(DIM),
        (false, _) if hovered => RAISED,
        (false, _) => CARD,
    };
    checkbox::Style {
        background: fill.into(),
        icon_color: ON_MINT,
        border: outline(
            if disabled {
                LINE
            } else if checked {
                MINT
            } else {
                EDGE
            },
            S4,
        ),
        text_color: Some(if disabled { DISABLED } else { TEXT }),
    }
}

pub fn input(_: &Theme, status: text_input::Status) -> text_input::Style {
    let focused = matches!(status, text_input::Status::Focused { .. });
    text_input::Style {
        background: CARD.into(),
        border: Border {
            color: if focused { MINT } else { EDGE },
            width: if focused { 2.0 } else { 1.0 },
            radius: R_CONTROL.into(),
        },
        icon: MUTED,
        placeholder: MUTED,
        value: TEXT,
        selection: MINT.scale_alpha(TINT_EDGE),
    }
}

pub fn search_icon() -> text_input::Icon<Font> {
    text_input::Icon {
        font: ICONS,
        code_point: SEARCH,
        size: Some(ICON.into()),
        spacing: S8,
        side: text_input::Side::Left,
    }
}

/// A thin scrollbar that overlays the content instead of reserving a gutter.
pub fn scrollbar() -> scrollable::Direction {
    scrollable::Direction::Vertical(scrollable::Scrollbar::new().width(6).scroller_width(6).margin(2))
}

/// Overlays the content: no gutter, so edges line up whether it scrolls or not.
pub fn scroll(theme: &Theme, status: scrollable::Status) -> scrollable::Style {
    let mut style = scrollable::default(theme, status);
    let active = !matches!(status, scrollable::Status::Active { .. });
    for rail in [&mut style.vertical_rail, &mut style.horizontal_rail] {
        rail.background = None;
        rail.border = Border::default();
        rail.scroller.background = if active { EDGE } else { LINE }.into();
        rail.scroller.border = Border { radius: R_PILL.into(), ..Default::default() };
    }
    style
}
