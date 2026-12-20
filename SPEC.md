# SPEC.md: what the settings app does

Product behaviour of `prism-sandbox-gui/`. `DESIGN.md` covers the look.

Each rule is tagged:

- **[Current]**: what the code did before the UI/UX audit fixes (commit
  `f7b0aa6`). Kept for reference; it no longer describes the app.
- **[Target]**: required behaviour. Built by the fixes for #5.
- **[Keep]**: behaviour that was already there and stays.

## 1. What the app manages

Three things, nothing else:

1. **The settings file**, `~/.config/prism-sandbox/instances.json` (or under
   `$XDG_CONFIG_HOME`). Per instance folder, three booleans: `keep_saves`,
   `online`, `audio`. The wrapper reads it at every launch. [Keep]
2. **The sandbox script**, `~/.local/bin/prism-sandbox`. The app carries its
   own copy and installs exactly that one. [Keep]
3. **One line in Prism's files**: `WrapperCommand` in `prismlauncher.cfg` and
   in the `instance.cfg` of instances that have "override commands" on. The
   one exception is "Give this instance its own command" (§4.2), which also
   sets `OverrideCommands`, `PreLaunchCommand` and `PostExitCommand` in that
   one `instance.cfg`. This also applies when disabling sandboxing for an
   instance that inherits Prism's default command. [Target]

Not managed: Prism accounts, Java, pre-launch and post-exit commands, the
"override commands" switch (except as above), resource limits, uninstalling
the sandbox script.

## 2. Words

- **Instance**: a folder under `~/.local/share/PrismLauncher/instances/`
  with an `instance.cfg`.
- **Sandboxed / Not sandboxed**: whether the instance launches through the
  sandbox script. Decided by Prism's files, not by the settings file.
- **Permission**: Saves, Network or Audio. Each is **Sealed** or **Open**.
- **Effective access**: what a launch really gets. Settings file OR flags in
  the instance's command. Either can open, neither can seal. [Keep]
- **Preset**: Locked down (none), Singleplayer (Saves + Audio), Multiplayer
  (all three). A shortcut that sets all three permissions. [Keep]

## 3. Scopes

| Thing | Scope | Stored in | Today | Target |
| --- | --- | --- | --- | --- |
| One permission | One instance, one setting | Settings file | Switch, saved at once | Same, with Undo (§4.1) |
| Preset | One instance, all three settings | Settings file | Button, saved at once | Same, with Undo |
| Default for a new instance | Global | Nowhere: always all sealed | Fixed | Fixed. No setting for it |
| Sandbox script | Global (per user) | `~/.local/bin` | Part of "Apply to Prism" | Its own change, can run alone (§4.2) |
| Prism's default command | Global: every instance without its own command | `prismlauncher.cfg` | Part of "Apply to Prism" | Its own change, names the instances it affects |
| An instance's own command | One instance | That `instance.cfg` | Part of "Apply to Prism" | Its own change per instance |
| Flags in an instance's command | One instance | `instance.cfg` → settings file | Part of "Apply to Prism" | Its own change per instance |

**[Current]** "Apply to Prism" does the last four rows for every instance in
one click. There is no smaller scope.

## 4. Save model

Two kinds of change, kept visibly apart. The word "Apply" is used for neither.

### 4.1 Permissions: saved at once

- A switch or preset writes the settings file immediately. It takes effect at
  that instance's next launch. [Keep]
- The file is written first. The screen changes only after the write
  succeeds. [Target] [Current: the screen changes even when the write fails.]
- After each change the change bar says what changed and when it takes
  effect, with **Undo**. Undo restores that instance's previous three values.
  One level, until the next change or selection. [Target]
- A preset is shown as selected only when effective access equals it.
  [Target] [Current: compares the settings file only, so "Locked down" can be
  lit while flags keep things open.]
- An entry with all three sealed is removed from the file. [Keep]
- Before every write the app checks the file is still what it loaded. If it
  changed on disk, the app reloads, tells the user, and does not write.
  [Target] [Current: the app overwrites the file from memory.]

### 4.2 Changes to Prism: review, then confirm

**[Target]** Changes to the script and to Prism's files go through four steps.
Nothing is written before step 3.

1. **Plan.** On every refresh the app works out the list of pending changes:

   | Change | Scope | Pending when |
   | --- | --- | --- |
   | Install or update the sandbox script | Global | Missing, not executable, or differs from the app's copy |
   | Set Prism's default command | Global | It is not exactly the script path |
   | Set this instance's own command | One instance | "Override commands" is on and its command is another program or empty |
   | Give this instance its own command | One instance | "Override commands" is off and Prism's default command is not the script |
   | Move this instance's flags into the app | One instance | Its command is the script plus flags |

   Each change knows its file, the old and new value, and its side effect in
   plain words ("mangohud will no longer run for this instance").

2. **Review.** A dialog lists the changes, each with a checkbox.
   - From the banner ("Review N changes…"): all ticked.
   - From an instance's page ("Sandbox this instance…", "Move into the
     app…"): only that instance's changes ticked.
   - From the script notice ("Update the sandbox…"): only the script ticked.
   - If the script is missing, its change is ticked and locked whenever any
     command change is ticked.
   - The default-command change lists the instances it affects by name.
   - "Give this instance its own command" and the default-command change are
     alternatives for the same instance; ticking one unticks the other for
     it. From the banner the default-command change is ticked. From an
     instance's page its own command is ticked.
   - Unticked changes stay pending. They are not remembered as "ignored".

3. **Confirm.** The primary button names the count ("Make 2 changes"). The
   app checks again that Prism is closed, then writes in this order: settings
   file (flag moves), script, `prismlauncher.cfg`, each `instance.cfg`. A
   failed settings-file write stops everything. A failed Prism file is
   reported and the rest continue. [Keep for the order and failure rules]

4. **Result.** Failed first, then changed. Unchanged items are one collapsed
   line. One row per instance. The result offers **Undo**: it puts back the
   previous `WrapperCommand` line in every file this run changed. Undo needs
   Prism closed, and is available until the next confirmed change or until
   the app quits. The last result stays reachable from a "Last change" line.
   Undo leaves the installed script and flags moved into the settings file
   as they are: neither closes anything, and the flags still open the same
   permissions. A file edited since the run is left alone and reported.

Kept from today: the one-time `.prism-sandbox.bak` copy beside each changed
Prism file; refusing while Prism runs; refusing a home path that would need
quoting; flags moved into the settings file before the command loses them.

**[Target]** An instance without its own command can be sandboxed alone.
"Give this instance its own command" turns "override commands" on in its
`instance.cfg` and sets its command to the script. Turning it on makes Prism
skip its global pre-launch and post-exit commands for that instance, so the
app copies them into the instance's `PreLaunchCommand` and `PostExitCommand`.
The review row says so in plain words and shows the copied commands; it also
says that later edits to Prism's global commands will not reach this instance.
Undo restores `OverrideCommands`, `WrapperCommand`, `PreLaunchCommand` and
`PostExitCommand` as they were.

**[Current]** The app never turns "override commands" on
(`prism.rs:367`). For such an instance the only fix is the default-command
change, which changes every instance without its own command.

**[Current]** One button, "Apply to Prism", runs everything at once with no
review and no undo. The result dialog appears after the files are written.

**[Target]** A sandboxed instance offers **Disable sandboxing…**. This
opens a separate danger confirmation with Cancel focused, never a checkbox
in the repair list. It clears only this instance's command. If inherited,
give the instance its own command and copy the hooks as above. Keep its
permissions, moving any flags into the settings file first. The normal
backup, recheck, result and Undo rules apply. It now counts as not
sandboxed and offers **Sandbox this instance…**.

### 4.3 Pending-change indicators [Target]

- List row: a small caution or danger badge when that instance has a pending
  change, plus its status text.
- Banner: the count and the highest severity.
- Instance page: a notice with the button for that instance's change.
- Nothing is called pending for permissions: they are already saved.

## 5. Abnormal states

| State | Today | Target |
| --- | --- | --- |
| Settings file invalid or unreadable | Red banner. Switches and presets disabled, "Apply" refused. Rows still say "Sealed", footer still says "Saved as you go" | Same blocking. Every row and page says "Won't start" with no sealed/open claim. No "saved" message. Banner offers "Reset settings file…" and "Copy path" |
| Reset the settings file | "Move it aside": one click, renames to `instances.json.broken`, replacing an older one | Confirm dialog that says every instance becomes sealed. Backup name carries a timestamp |
| Settings file changed by something else | Ignored, later overwritten | Reloaded on focus and before every write (§4.1) |
| Saving fails | Screen shows the new value, error in the footer | Screen keeps the old value. Error banner with "Try again" |
| Prism is running | Found out only after pressing "Apply": refusal dialog | Review stays available. Confirm and Undo are disabled with the reason until Prism closes and the window refreshes. Permissions stay editable |
| Prism's files unreadable | Red banner with the error | Same |
| No Prism settings found | Refusal dialog after pressing "Apply" | Banner says Prism must be started once. No button that cannot work |
| Home path needs quoting | Refusal dialog with hand-install steps | Same text, shown as a banner, no "Try again" |
| Instance not sandboxed | Page shows working "Sealed" switches and a lit "Locked down" preset | No switches. One card: what it means, why, and "Sandbox this instance…". Stored permissions shown read-only as "Once sandboxed: …" |
| Flags in an instance's command | That switch is disabled, labelled `OPEN BY --flag`. Fix is the global "Apply" | Switch disabled, reason in plain words, "Move into the app…" for that instance |
| Instance has its own pre-launch or post-exit command | Caution note | Same note. No action: the app does not edit those |
| An `instance.cfg` can't be read | Instance silently missing from the list | Listed as "Can't be read", not counted as not sandboxed. Show the file to check, never offer an empty review |
| Settings for a folder that no longer exists | Kept in the file, never shown | Kept. Details section shows the count and "Remove unused entries…" |

## 6. Screens

### Main window

- **Zoom**: scale the whole app for this session in 10% steps from 70%
  to 150%. Start at 100%. Use the list controls or keyboard. [Target]
- **Instance list**: search (name and folder), filter (All / Open / Not
  sandboxed), rows sorted by name. [Keep] Natural sort, so "Pack 2" comes
  before "Pack 10". [Target]
- **Selection**: starts on the first instance. [Current] Starts on the first
  instance with something to fix, else the first. If a search or filter hides
  the selected instance, the first visible one is selected. [Target]
- **Banner**: one, by priority: Prism's files unreadable → settings file
  invalid → save failed → instances not sandboxed → script missing or out of
  date → flags in commands. None when all is fine. [Target] [Current: up to
  two banners plus a footer; an "Apply to Prism" button is always shown.]
- **Instance page**, top to bottom: name and version, status pill, one
  sentence on what mods can and can't do, notices, presets, three permission
  rows, "Always sealed" list, Details (settings file path, script path, this
  instance's command). [Target] [Current: same content as three tall tiles
  plus a large ring and a footer bar.]
- **Empty state**: where the app looks for instances and what to do. No
  filters, no seal, no save message. [Target]
- **Refresh**: when the window gains focus the app re-reads Prism's files.
  [Keep] It also re-reads the settings file and checks whether Prism runs.
  [Target] [Current: the settings file is re-read only while it is invalid.]

### Dialogs

- **Review changes** (§4.2 step 2). [Target]
- **Result** (§4.2 step 4). [Current: exists, lists every instance, no Undo.]
- **Confirm reset** of the settings file. [Target]
- Refusals become banners or disabled buttons with a reason (§5). A dialog
  that offers "Try again" appears only when trying again can work. [Target]
- All dialogs follow `DESIGN.md` §5: Esc closes, Enter confirms, they fit any
  window. [Target] [Current: mouse only, fixed 580 wide.]

## 7. Flows

1. **First run.** Banner: "Prism isn't using the sandbox yet" → "Review 2
   changes…" → script + default command listed → "Make 2 changes" → result.
2. **Open one permission.** Select the instance → flip Network → change bar:
   "Network opened for X. Takes effect at the next launch. Undo".
3. **Sandbox one instance.** Select it → "Sandbox this instance…" → review
   shows its one change and what stops running → confirm → result with Undo.
4. **After an app update.** Banner: "The sandbox script is out of date" →
   "Update the sandbox…" → one change → confirm.
5. **Broken settings file.** Banner explains that no instance will start →
   fix by hand (the app reloads on focus) or "Reset settings file…" → confirm.
6. **Regret.** "Undo" on the change bar (permissions) or in the result
   (Prism). Later: the `.prism-sandbox.bak` files, by hand.

## 8. Decisions

1 and 2 were confirmed by the owner. 3 is the owner's choice. 4 and 5 pick the
conservative option. Change any of them only with the owner's say.

1. Permissions keep saving at once, with Undo. Not staged behind a per-instance
   Save button.
2. Unticked changes are not remembered. An instance left unsandboxed on
   purpose stays flagged red and counts in the banner. No "leave unsandboxed"
   mark.
3. An instance on Prism's default command can be sandboxed alone: the app
   turns "override commands" on for it and copies Prism's global pre-launch
   and post-exit commands into it (§4.2).
4. No bulk edit and no default permissions for new instances. New instances
   are always sealed.
5. An invalid settings file blocks changes to Prism too, as today.
