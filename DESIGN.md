# Prism Sandbox desktop design

The library answers “Which pack needs attention?” The editor answers “What can its mods do next time?” Keep setup, everyday permissions and technical details separate.

## Library

- Use the darkest surface for navigation. Lead with search and All / Online / No sandbox. Counts describe the library; search narrows the rows. No matches means no editable pack.
- Give each folder a stable pixel landscape. Repeat its colours in the editor so a pack remains recognizable after sorting or searching. Landscapes are decorative, not a security indicator. Keep names and statuses as text, with full names and folder identifiers in tooltips.
- Below each name, list actual grants, or the reason they cannot be shown. Keep protection or caution icons aligned at the right. The violet selection background and white keyboard outline are independent of status.
- Keep setup, review, the previous Prism result and zoom in the library, not in every pack’s settings. When space is short, let these scroll with the list.

## Editor

- A panoramic header identifies the instance, its sandbox status, Minecraft version and loader when known. Keep text over the dark end of the scene. Give long names two lines and a tooltip.
- Profiles are shortcuts with a description, not tabs. Check the exact match or say Custom. A locked profile would contradict a launch flag.
- Keep permissions in one group. Each row names the capability, explains its consequences, and has one switch. Clicking anywhere in the row changes that permission. Make saved changes reversible without scrolling.
- Put permanent restrictions and the settings-persistence exception below the switches. Keep disabling protection away from the main controls. Paths, command source, and cleanup live in Details.
- Without a sandbox, replace the editor with a reason, a local repair action and a read-only preview of saved access. Never show a working-looking switch where it has no effect.

## Visual language

Deep indigo surfaces, violet selection and actions, mint protection, amber cautions, red failures. Use words and shapes with colour. Bricolage Grotesque for UI, JetBrains Mono for paths and commands, Lucide for icons. State changes never depend on motion. Use quiet dividers inside related controls rather than boxing every item.

Start at 1120 × 760. Below 960 logical pixels, reduce margins and sidebar width. Below 720, show one pane with Back. Stack profiles when the editor has less than 504 pixels. Keep the scrollable editor centered on large screens. Test narrow, wide, long-name, error, empty, and many-instance layouts at desktop zoom levels.

## Dialogs and input

Keep the question and actions visible while the body scrolls. Review shows paths, current and proposed commands, affected packs and side effects. Cancel receives initial focus before removing protection or data. Esc or a click outside cancels. Tab and Shift+Tab navigate; Enter and Space activate. Preserve keyboard access to search, selection, permissions, review, Undo and zoom.
