# DESIGN.md: design rules for the settings app

Rulebook for `prism-sandbox-gui/`. Every UI change follows it. A change that
needs something not listed here adds it to this file in the same commit.
`SPEC.md` says what the app does; this file says how it looks and behaves.

Status: the code follows this since the fixes for the UI/UX audit (#5).
Departures found while building it are written into the rules below. All
values live in `src/theme.rs`; `src/main.rs` and `src/view.rs` never contain a
colour, a font size, a radius or a spacing number that is not a token.

## 1. Colour

| Token | Value | Use |
| --- | --- | --- |
| `INK` | `#080b0e` | Window background |
| `PANEL` | `#0c1115` | Instance list pane |
| `CARD` | `#12191e` | Cards, inputs, secondary buttons |
| `RAISED` | `#19232a` | Hover and selected fill |
| `LINE` | `#22303a` | Hairlines and card edges. Decoration only |
| `EDGE` | `#5b6f7c` | Border of anything you can click or type in |
| `TEXT` | `#e9f1f0` | Primary text |
| `SOFT` | `#9eadb3` | Secondary text |
| `MUTED` | `#7f9099` | Captions, placeholders, counts (was `#62737c`, which fails contrast) |
| `DISABLED` | `#62737c` | Disabled text only |
| `MINT` | `#4fe3b0` | Safe: sandboxed, sealed, done |
| `AMBER` | `#ffb454` | Caution: access the user opened, or something to review |
| `RED` | `#ff6b6b` | Danger: not sandboxed, failed, will not start |
| `ON_MINT` | `#04231a` | Text and icons on a mint fill |
| `ON_AMBER` | `#1c1204` | Switch knob on an amber track |

Rules:

- Mint, amber and red mean state. Never use them for "selected", "hovered" or
  decoration. Selected is `RAISED` fill + `EDGE` border + `TEXT`.
- The one exception: the primary button is mint, because the primary action
  always moves toward safe. The focus ring is mint too.
- Tinted surface (banner, pill, badge): fill = the state colour at 12% alpha,
  border = the state colour at 35% alpha. No other alpha values.
- Flat fills only. No gradients, no shadows: a dialog stands apart by the
  scrim and its tinted border. (A shadow left stale patches under the
  software renderer.)
- Scrim behind a dialog: `INK` at 72% alpha.
- State is never shown by colour alone. A word or an icon shape goes with it.

## 2. Spacing, radius, size

Spacing scale, in px: **4, 8, 12, 16, 24, 32**. Nothing else.

- Inside a control (icon to label): 8.
- Between lines of one item: 4.
- Between items in a group: 8. Between groups: 16. Between sections: 24.
- Card and banner padding: 16. Dialog padding: 24.
- Pane padding: 24 in Wide, 16 in Medium and Narrow (see §6).

Radius: **12** controls (buttons, inputs, list rows, badges), **16** cards and
banners, **20** dialogs, **999** pills and switches. Nothing else.

Control heights: button 36, small button and segment 28, input 36, list row
52, switch 44×24 with an 18 knob. Minimum click target 28×28.

## 3. Type

Fonts: Bricolage Grotesque for all UI text. JetBrains Mono only for file
paths, command lines, flags and counts. Never mono for labels or sentences.

| Role | Size / line height | Weight | Use |
| --- | --- | --- | --- |
| Display | 28 / 1.15 | ExtraBold | Instance name, empty-state title. Max 2 lines |
| Title | 20 / 1.2 | ExtraBold | App name, dialog title |
| Heading | 16 / 1.3 | Semibold | Banner title, permission name |
| Body | 14 / 1.4 | Regular, Semibold for names and button labels | Default |
| Small | 12 / 1.35 | Regular, Semibold in pills | Status, captions, hints |

- Five sizes. Whole pixels only. Nothing below 12.
- Sentence case everywhere. No all-caps labels.
- Section captions are Small, Semibold, `MUTED`.

## 4. Icons

Lucide subset in `fonts/` only. Sizes: **14** next to Small text, **16** in
buttons and next to Body text, **20** in badges, **28** as a dialog or
empty-state header. An icon takes the colour of the text beside it unless it
is a state icon.

- Badge: 36×36, radius 12, 20 icon, tinted with the state colour.
- Small badge: 24×24 circle, 14 icon. For rows in a list.
- Seal (the ring): 28 in the list, 40 beside the instance name. No larger
  seal. Arcs run clockwise from the upper left: saves, network, audio. It
  always sits beside text that says the same thing.
- One meaning per icon. Shield = sandbox, lock = sealed, open lock = open,
  triangle = caution, x-circle = failed.

## 5. Components

Every interactive component defines six states: default, hover, pressed,
focus, disabled, and selected where it applies.

- **Hover**: fill one step up (`CARD` → `RAISED`; mint + 12% white).
- **Pressed**: fill one step down from default. Not the same as hover.
- **Focus**: the control's border turns 2px mint, so focus never moves the layout.
  Shown for keyboard focus; a mouse press hides it.
- **Disabled**: `DISABLED` text, `CARD` fill, `LINE` border, 40% opacity on
  any state colour inside it, no hover. The reason is written beside it. A
  disabled control never keeps a "selected" or "on" highlight at full strength.

### Buttons

Label is a verb plus its object ("Sandbox this instance"). Optional 16 icon
on the left. A label ends in "…" when it opens a dialog.

| Kind | Look | Use |
| --- | --- | --- |
| Primary | `MINT` fill, `ON_MINT` text | The one action that finishes the task. At most one per pane and per dialog |
| Secondary | `CARD` fill, `EDGE` border, `TEXT` | Everything else, including Close and Done |
| Danger | No fill, red 35% border, `RED` text | Removes protection or discards data. Always opens a confirm dialog |
| Quiet | No fill, no border, `SOFT` text | Undo, Back, Details |

### Switch

Off: `RAISED` track with `EDGE` border, `SOFT` knob. On: `AMBER` track,
`ON_AMBER` knob. On always means more access, so on is amber, never mint.
The whole permission row toggles it. Disabled: 40% opacity, a 14 lock icon and
a reason line.

### Permission row

One per permission, same layout at every width: badge, name (Heading), state
word ("Sealed" in mint or "Open" in amber, Small Semibold), one sentence on
what it does now (Body, `SOFT`), one sentence on the risk (Small, with a 14
caution icon), switch at the right. Height follows content. No fixed heights.

### Presets and filters

Segmented control: one container, radius 12, `EDGE` border, segments 28 high.
Selected segment: `RAISED` fill, `TEXT`. Others: `SOFT`. Counts are mono 12,
`MUTED`. A preset shows as selected only when the instance's effective access
equals it.

### Input

`CARD` fill, `EDGE` border, 16 icon on the left, a clear (×) button when it
has text. Placeholder `MUTED`. Focus: mint ring.

### List row

Seal 28, name (Body Semibold, one line, ellipsis, full name in a tooltip),
status (Small, in the state colour). Hover `CARD`. Selected `RAISED` +
`EDGE` border. A row with something to fix carries a small badge at the right.

### Pill

Static status only: 24 high, tinted, 14 icon + Small Semibold text. A pill is
never clickable and nothing clickable is pill-shaped. Lists of facts ("Always
sealed: Home folder · SSH keys · …") are plain Small text, not pills.

### Banner

Keep the instance page about that instance. In Wide and Medium, show global
status under the app name (14 icon and Small text, detail in a tooltip).
Put its secondary review or script action above Zoom. In Narrow, show the
full status on the list only; Back returns to it. When all is fine, use the
one-line mint status under the app name.

Only blocking errors and empty-state setup get a banner in the content pane.
Priority: error, then danger, then caution. Anatomy: badge, title (Heading),
one sentence (Small, `SOFT`), at most one primary and one quiet button.

Notices inside the page are one line: 14 state icon + Small `SOFT` text +
optional quiet button. Only the icon takes the state colour.

### Dialog

- Width = min(560, window − 32). Max height = window − 32.
- Header and button row are pinned. Only the body scrolls.
- Buttons right-aligned, primary rightmost. In a confirm for a Danger action,
  focus starts on Cancel.
- Esc and a click on the scrim close it (same as Cancel). Enter runs the
  focused button, or the primary when nothing is focused.
- Tint the border with the state colour of the outcome. One 28 header icon.

### Change bar

After a change that saved by itself, one line at the bottom of the content
pane: what changed, when it takes effect, and a quiet "Undo". It stays until
the next change or selection. Errors never go here; they get a banner.

## 6. Layout and resizing

Window: default 1040×720, minimum 480×480. Tiling compositors ignore the
minimum, so nothing may overlap, clip a control, or wrap one word per line at
any size down to 360×360. Below that, scrolling is enough.

Breakpoints on window width `W`:

| Mode | `W` | Layout |
| --- | --- | --- |
| Wide | ≥ 960 | List pane 280 + content pane. Content max width 880, aligned left beside the list |
| Medium | 720–959 | List pane 240 + content pane |
| Narrow | < 720 | One pane. The list fills the window; choosing an instance shows its page with a "Back" button |

Inside the content pane, by its own width `C`:

- Permission rows: always one column.
- Banner: text and button side by side when `C` ≥ 560. Otherwise the button
  goes under the text at full width.
- Preset segments: one row when `C` ≥ 480, otherwise stacked.
- Header: seal 40, then the name. The name wraps to 2 lines, then ellipsis.

Rules:

- One scroll region per pane. Only the banner is pinned. No footer bar.
- No fixed heights on anything that holds text.
- A Zoom row at the bottom of the list uses small secondary buttons for
  minus, the current percentage (reset), and plus. Each has a shortcut
  tooltip. In Narrow the list header scrolls with the rows to leave room.
  All breakpoints and sizes use logical pixels after zoom.
- A text block is never narrower than 160. If it would be, the row becomes a
  column.
- File paths truncate in the middle and show the full path in a tooltip.
- The scrollbar overlays the content. It does not reserve a gutter.
- Build breakpoints with iced's `responsive` widget. Do not hard-code
  per-window-size special cases elsewhere.

Check every UI change at 480×480, 720×540, 960×640, 1280×800 and 1920×1200,
with a 90-character instance name and 60 instances. Headless:
`ICED_BACKEND=tiny-skia` under Xvfb or sway with `WLR_BACKENDS=headless`.

## 7. Motion

150 ms, ease-out. Only the switch and the seal animate. Layout never
animates. Nothing depends on seeing an animation.

## 8. Copy

Vocabulary. Use these words and no synonyms:

| Say | For | Not |
| --- | --- | --- |
| Sandboxed / Not sandboxed | Whether an instance launches through the sandbox | exposed, guard, "No sandbox" |
| Sealed / Open | State of one permission | granted, locked down (except as the preset name), forced |
| Saves, Network, Audio | The three permissions | worlds, online, sound, `--flags` |
| Settings file | `instances.json` | config, the file |
| Prism's default command | Prism's global wrapper command | global wrapper command |
| This instance's own command | A per-instance wrapper command | override |

- "Wrapper", flags and file paths are details. They go in a secondary line or
  a Details section in mono, never in a title, button or status pill.
- No button is called "Apply". Name the result: "Sandbox this instance",
  "Update the sandbox", "Review 3 changes…".
- Short sentences. Say what is true now, then what the user can do.
- An error says what happened, what it means for the user, and the next step.
  Paths are shown with `~`.
- A message about a change says when it takes effect ("at the next launch").
- Numbers as digits. No exclamation marks. No "please". No blame.

## 9. Accessibility

- Text contrast ≥ 4.5:1. Borders of controls and the focus ring ≥ 3:1.
- Every action works from the keyboard: Tab and Shift+Tab move focus, Enter
  and Space activate, arrow keys move in the list and in segmented controls,
  Esc closes a dialog or clears the search, Ctrl+F focuses the search.
  Ctrl++ or Ctrl+= zooms in, Ctrl+- zooms out, Ctrl+0 resets zoom.
- Focus is always visible and never lost: closing a dialog returns focus to
  the control that opened it.
- Colour is never the only signal (§1).
- Click targets ≥ 28×28; the primary action ≥ 36 high.
- Text stays readable when the window is small: reflow, don't shrink.
- iced 0.14 gives screen readers nothing [INFERENCE: not tested]. Keep labels
  as real text, not drawn on a canvas, so this can be added later.
