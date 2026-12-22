# Prism Sandbox desktop design

The main window is an access board. A player should be able to compare packs, turn off microphone access across a library, and check the exact impact without opening a single pack.

## Reading the board

- Give each pack a row and each capability a fixed column. Keep control positions stable across rows. Use a small pixel island keyed by folder as a landmark, never a security indicator. Show the name, version or folder and disclose the full identity on hover.
- Put setup and problems ahead of filters. A pack outside the sandbox has no meaningful permission cells: show full access and a local repair instead. A button names what it does and to how many packs ("Protect 3 packs…"), never "Review changes" for changes the user did not make. Distinguish unreadable files from missing protection. Mark command-enforced grants with locks.
- Use deep navy surfaces, lime for actions and drafts, mint for protection, coral for exposure and errors. Colour open capabilities consistently: amber for worlds, cyan for network, lilac for sound and microphone. Always name the state in words. Keep Bricolage Grotesque for controls, JetBrains Mono for paths and counts, Lucide for icons.
- Start at 1120 × 820. Below 720 logical pixels of content, put controls under names, not behind a second navigation step. Scroll the header along with rows on short or narrow windows. Keep review and save status in reach at the bottom.

## Editing

- Clicking a state proposes its opposite. Show a check and outline on pending cells. The shield opens the command review for that pack. Clicking a name opens a full page with Access, Profiles, Shared paths and Danger zone. Profiles appear only on their own tab and in batch edits. Back returns to the board. At the far right of the page's header, one shield shows and changes the pack's sandbox: green with a check while on, red with a line through it while off. Its tooltip says the state and the action in words. Keep the save bar available on both surfaces.
- Board checkboxes select packs. Shift-click extends the selection. Packs outside the sandbox can be selected too. Allow turning the sandbox on or off for the selection, and setting one capability independently of the others. Never turn a mixed selection into its opposite by toggling every row.
- Explain what each exception exposes on the computer. Separate SandboxCheck’s immediate installation from proposed access. Surface checksum warnings on every page they concern, each with the button that fixes it. About identifies the release and puts a check beside each file whose SHA-256 matches, a warning beside the others.
- Shared paths starts with a table of common folders, one row each, with None, Read only and Read/write. None is the default.
- Review is a list of differences, not a second copy of the board. It covers only what the pressed button named, so it has nothing to tick. Include names and folder identifiers, old and new values, and the consequences. Group repeated warnings once. Keep access saves separate from Prism repairs and command history.

## Dialogs and input

Keep the question and actions visible while the body scrolls. Review shows paths, current and proposed commands, affected packs and side effects. Cancel receives initial focus before removing protection or data. Esc or a click outside cancels. Tab and Shift+Tab navigate; Enter and Space activate. Preserve keyboard access to search, selection, permissions, review, Undo and zoom.
