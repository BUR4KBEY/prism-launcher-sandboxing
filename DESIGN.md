# Prism Sandbox desktop design

The main window is an access board. A player should be able to compare packs, turn off microphone access across a library, and check the exact impact without opening a single pack.

## Reading the board

- Give each pack a row and each capability a fixed column. Keep control positions stable across rows. Use a small pixel island keyed by folder as a landmark, never a security indicator. Show the name, version or folder and disclose the full identity on hover.
- Put setup and problems ahead of filters. A pack outside the sandbox has no meaningful permission cells: show full access and a local repair instead. Distinguish unreadable files from missing protection. Mark command-enforced grants with locks.
- Use deep navy surfaces, lime for actions and drafts, mint for protection, coral for exposure and errors. Colour open capabilities consistently: amber for worlds, cyan for network, lilac for sound and microphone. Always name the state in words. Keep Bricolage Grotesque for controls, JetBrains Mono for paths and counts, Lucide for icons.
- Start at 1120 × 820. Below 720 logical pixels of content, put controls under names, not behind a second navigation step. Scroll the header along with rows on short or narrow windows. Keep review and save status in reach at the bottom.

## Editing

- Clicking a state proposes its opposite. Show a check and outline on pending cells. The shield opens the command review for that pack. Clicking a name opens a full page with Access, Profiles, Shared paths and Danger zone. Back returns to the board. Keep the save bar available on both surfaces.
- Board checkboxes select packs. Shift-click extends the selection. Allow setting one capability independently of the others across the selection. Never turn a mixed selection into its opposite by toggling every row.
- Explain what each exception exposes on the computer. Separate SandboxCheck’s immediate installation from proposed access. Surface checksum warnings above the page and identify the release in About.
- Review is a list of differences, not a second copy of the board. Include names and folder identifiers, old and new values, and the consequences. Group repeated warnings once. Keep access saves separate from Prism repairs and command history.

## Dialogs and input

Keep the question and actions visible while the body scrolls. Review shows paths, current and proposed commands, affected packs and side effects. Cancel receives initial focus before removing protection or data. Esc or a click outside cancels. Tab and Shift+Tab navigate; Enter and Space activate. Preserve keyboard access to search, selection, permissions, review, Undo and zoom.
