//! The look: a dark vault where mint means sealed, amber means opened on
//! purpose and red means not sandboxed at all.

use iced::font::{Family, Weight};
use iced::widget::{button, container, scrollable, text, text_input};
use iced::{Background, Border, Color, Font, Gradient, Shadow, Theme, Vector, color, gradient, theme};

pub const FONTS: [&[u8]; 5] = [
    include_bytes!("../fonts/BricolageGrotesque-Regular.ttf"),
    include_bytes!("../fonts/BricolageGrotesque-SemiBold.ttf"),
    include_bytes!("../fonts/BricolageGrotesque-ExtraBold.ttf"),
    include_bytes!("../fonts/JetBrainsMono-Medium.ttf"),
    include_bytes!("../fonts/Lucide-subset.ttf"),
];

pub const BODY: Font = Font::with_name("Bricolage Grotesque");
pub const STRONG: Font = Font { weight: Weight::Semibold, ..BODY };
pub const DISPLAY: Font = Font { weight: Weight::ExtraBold, ..BODY };
pub const MONO: Font = Font { family: Family::Name("JetBrains Mono"), weight: Weight::Medium, ..Font::DEFAULT };
pub const ICONS: Font = Font::with_name("lucide");

pub const INK: Color = color!(0x080b0e);
pub const PANEL: Color = color!(0x0c1115);
pub const CARD: Color = color!(0x12191e);
pub const RAISED: Color = color!(0x19232a);
pub const LINE: Color = color!(0x22303a);
pub const TEXT: Color = color!(0xe9f1f0);
pub const SOFT: Color = color!(0x9eadb3);
pub const MUTED: Color = color!(0x62737c);
/// Sealed: the sandbox blocks it.
pub const MINT: Color = color!(0x4fe3b0);
/// Open: access the user granted.
pub const AMBER: Color = color!(0xffb454);
/// Not sandboxed, or broken.
pub const RED: Color = color!(0xff6b6b);

// Glyphs from the bundled Lucide subset.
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
pub const WARNING: char = '\u{e193}';
pub const ZAP: char = '\u{e1b4}';
pub const USER: char = '\u{e19f}';
pub const USERS: char = '\u{e1a4}';
pub const DONE: char = '\u{e226}';
pub const FAILED: char = '\u{e084}';
pub const ARROW: char = '\u{e049}';
pub const BROKEN_FILE: char = '\u{e319}';
/// In the order of the three permissions.
pub const PERMISSION_GLYPHS: [char; 3] = [SAVES, NETWORK, AUDIO];

pub fn theme() -> Theme {
    Theme::custom(
        "Prism Sandbox",
        theme::Palette { background: INK, text: TEXT, primary: MINT, success: MINT, warning: AMBER, danger: RED },
    )
}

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

fn fade(top: Color, bottom: Color) -> Background {
    Gradient::Linear(gradient::Linear::new(std::f32::consts::PI).add_stop(0.0, top).add_stop(1.0, bottom)).into()
}

pub fn sidebar(_: &Theme) -> container::Style {
    container::Style { background: Some(PANEL.into()), ..Default::default() }
}

pub fn rule(_: &Theme) -> container::Style {
    container::Style { background: Some(LINE.into()), ..Default::default() }
}

pub fn stage(_: &Theme) -> container::Style {
    container::Style { background: Some(fade(color!(0x0b1014), INK)), ..Default::default() }
}

/// A flat card. `tint` colours its edge and wash; `strength` is 0 for neutral.
pub fn card(tint: Color, strength: f32) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: Some(fade(mix(CARD, tint, 0.10 * strength), mix(CARD, tint, 0.03 * strength))),
        border: outline(mix(LINE, tint, 0.55 * strength), 16.0),
        ..Default::default()
    }
}

pub fn pill(color: Color) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: Some(color.scale_alpha(0.12).into()),
        border: outline(color.scale_alpha(0.35), 99.0),
        text_color: Some(color),
        ..Default::default()
    }
}

pub fn chip(_: &Theme) -> container::Style {
    container::Style {
        background: Some(RAISED.into()),
        border: outline(LINE, 99.0),
        text_color: Some(SOFT),
        ..Default::default()
    }
}

pub fn badge(color: Color) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: Some(color.scale_alpha(0.14).into()),
        border: outline(color.scale_alpha(0.30), 12.0),
        ..Default::default()
    }
}

/// The track and the knob of a switch, `amount` of the way to on.
pub fn track(amount: f32) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: Some(mix(LINE, AMBER, amount).into()),
        border: Border { radius: 99.0.into(), ..Default::default() },
        ..Default::default()
    }
}

pub fn knob(amount: f32) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: Some(mix(SOFT, color!(0x1c1204), amount).into()),
        border: Border { radius: 99.0.into(), ..Default::default() },
        ..Default::default()
    }
}

pub fn scrim(_: &Theme) -> container::Style {
    container::Style { background: Some(Color { a: 0.72, ..INK }.into()), ..Default::default() }
}

pub fn dialog(tint: Color) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: Some(fade(mix(RAISED, tint, 0.08), CARD)),
        border: outline(mix(LINE, tint, 0.45), 22.0),
        shadow: Shadow { color: Color::BLACK.scale_alpha(0.6), offset: Vector::new(0.0, 24.0), blur_radius: 80.0 },
        ..Default::default()
    }
}

/// An instance in the list.
pub fn row(selected: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
        button::Style {
            background: (selected || hovered).then(|| if selected { RAISED } else { CARD }.into()),
            border: outline(if selected { LINE } else { Color::TRANSPARENT }, 12.0),
            text_color: TEXT,
            ..Default::default()
        }
    }
}

/// A permission tile: neutral while sealed, amber once open.
pub fn tile(amount: f32) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let lift = match status {
            button::Status::Hovered => 1.0,
            button::Status::Pressed => 0.5,
            _ => 0.0,
        };
        let base = mix(CARD, RAISED, lift);
        let wash = 0.13 + 0.05 * lift;
        button::Style {
            background: Some(fade(mix(base, AMBER, wash * amount), mix(base, AMBER, 0.03 * amount))),
            border: outline(mix(mix(LINE, MUTED, lift), AMBER, (0.6 + 0.4 * lift) * amount), 18.0),
            text_color: if status == button::Status::Disabled { MUTED } else { TEXT },
            ..Default::default()
        }
    }
}

/// A preset or filter: quiet until it is the active one.
pub fn choice(active: bool, radius: f32) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
        button::Style {
            background: Some(
                if active {
                    MINT.scale_alpha(0.10)
                } else if hovered {
                    RAISED
                } else {
                    CARD
                }
                .into(),
            ),
            border: outline(
                if active {
                    MINT.scale_alpha(0.55)
                } else if hovered {
                    MUTED
                } else {
                    LINE
                },
                radius,
            ),
            text_color: match (active, status) {
                (_, button::Status::Disabled) => MUTED,
                (true, _) => MINT,
                (false, _) => SOFT,
            },
            ..Default::default()
        }
    }
}

/// The main action. Loud when there is something to apply, quiet otherwise.
pub fn action(loud: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
        if loud {
            button::Style {
                background: Some(fade(mix(MINT, Color::WHITE, if hovered { 0.35 } else { 0.12 }), MINT)),
                border: Border { radius: 12.0.into(), ..Default::default() },
                text_color: color!(0x04231a),
                ..Default::default()
            }
        } else {
            button::Style {
                background: Some(if hovered { RAISED } else { CARD }.into()),
                border: outline(if hovered { MUTED } else { LINE }, 12.0),
                text_color: TEXT,
                ..Default::default()
            }
        }
    }
}

pub fn search(_: &Theme, status: text_input::Status) -> text_input::Style {
    let focused = matches!(status, text_input::Status::Focused { .. });
    text_input::Style {
        background: CARD.into(),
        border: outline(if focused { MINT.scale_alpha(0.6) } else { LINE }, 12.0),
        icon: MUTED,
        placeholder: MUTED,
        value: TEXT,
        selection: MINT.scale_alpha(0.3),
    }
}

pub fn search_icon() -> text_input::Icon<Font> {
    text_input::Icon {
        font: ICONS,
        code_point: SEARCH,
        size: Some(15.0.into()),
        spacing: 10.0,
        side: text_input::Side::Left,
    }
}

pub fn scroll(theme: &Theme, status: scrollable::Status) -> scrollable::Style {
    let mut style = scrollable::default(theme, status);
    let active = !matches!(status, scrollable::Status::Active { .. });
    for rail in [&mut style.vertical_rail, &mut style.horizontal_rail] {
        rail.background = None;
        rail.scroller.background = if active { MUTED } else { LINE }.into();
        rail.scroller.border = Border { radius: 99.0.into(), ..Default::default() };
    }
    style
}
