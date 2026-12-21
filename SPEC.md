# Prism Sandbox settings app

The goal is to protect the computer from malicious Minecraft mods, not to protect the instance. The app controls the next launch. It does not run a pack, judge mod safety or certify a running process. See DESIGN.md for the interface.

## Find a pack

Read Prism’s `instances` directory and `prismlauncher.cfg` on startup and focus. Sort names naturally. Search names, folders, Minecraft versions and loaders without case sensitivity. Ctrl+F focuses search, Enter inspects the first match, Esc clears the query and selection.

A name opens that instance’s page; Esc returns to the board. Shift-click a checkbox or name to include all editable rows between the last checked pack and the target, in visible order. The board’s On and Protect controls use the same local command reviews as the instance page.

- **All packs** includes unreadable instances. Show which file to check, not a repair that cannot work.
- **Online**, **Mic access** and **Temporary** filter on saved sandbox access including launch flags, not proposed changes. Counts describe the entire library. An unused permission for a pack outside the sandbox does not qualify it.
- **No sandbox** shows instances whose effective command is empty or runs something else. Keep them visible even when the user deliberately disabled sandboxing.
- **Show edits** clears search and restricts the board to pending changes. Return to All packs when none remain.

No instances: explain where Prism stores packs and how to create one. If Prism has never saved its settings, ask the user to start and close it first. If configured, offer to set up the sandbox even before creating a pack.

The board offers session zoom from 70% to 150% in 10% steps (Ctrl++ / Ctrl+- / Ctrl+0).

## Choose access

Read `instances.json` under `$XDG_CONFIG_HOME/prism-sandbox` or `~/.config/prism-sandbox`. Keys are instance folder names. Each entry requires `keep_saves`, `online`, `audio` booleans and optionally lists named exceptions (`allow`) and absolute, unlinked file or directory grants (`mounts`, each with `path` and `writable`). Missing entries grant none. Launch flags add access to the stored settings; a switch or profile cannot revoke a flag. Explain where it comes from and offer migration.

Save named snapshots of the proposed policy in adjacent `profiles.json`. Replacing or deleting a profile never changes an instance. Applying one replaces all optional access in the draft, including exceptions. Review every grant, revocation and mount mode. Keep all-false entries when they contain exceptions.

- Locked down grants none. Game and mod settings still persist after normal exit.
- Singleplayer keeps worlds and enables audio, including microphone access.
- Multiplayer also shares the network, including local services. A mod can send out the session token.
- Disabling saves hides existing worlds on the next launch; it does not delete them. New disposable worlds disappear on exit.

Select only editable packs in view. Changing the search or filter clears selection but preserves drafts. Batch actions set one permission or apply a profile to all selected packs. Disable options that would revoke any forced grant; never copy a command-only grant into settings as a side effect of a profile.

Stage edits by folder, dropping unchanged proposals. Review access (Ctrl+S) includes hidden edits too. Save changes writes one atomic update, removing all-false entries for edited folders. Offer retry on failure. Discard abandons the draft. Ask before quitting with unsaved edits. While editing, defer Prism changes and cleanup until save or discard.

Undo (Ctrl+Z outside search with no draft) restores the last saved batch together. Refresh before saving or undoing. If settings or the pack list and its access details changed externally, invalidate stale proposals, selection and Undo, and notify the user. Preserve removed folders’ settings unless cleanup is confirmed in Details.

Invalid settings block permission and Prism changes. Show the error and offer to copy the path or reset with confirmation. Reset moves the original to a unique timestamped backup. Commands outside the sandbox still run outside it. Unreadable Prism files and unsupported home paths get actionable errors.

## Optional diagnostics

SandboxCheck is an independent opt-in for Minecraft 1.21.1 with NeoForge 21.1.x. The checkbox changes the mods folder immediately, while Prism is closed. Never overwrite unknown files. Warn on app, bundled or selected instance JAR checksum mismatches. About links to source and release attestation; offline checks against installed hashes do not authenticate a publisher.

The headless JSON interface uses folder identifiers. Discover actions and grants with `--help`. Reads and plans never write. Require `--apply` for writes and report failures with nonzero status.

## Change Prism

Prism’s `WrapperCommand` determines whether each pack uses the sandbox, not the existence of stored permissions. Use the instance command only when `OverrideCommands` is on. Warn about custom pre-launch and post-exit commands outside the sandbox. Show a missing, non-executable or outdated script rather than claiming verified protection.

1. Plan installation or update of the bundled `~/.local/bin/prism-sandbox`, Prism’s default command, individual commands, and migration of command flags. Show the files, before and after values, side effects, and names of instances inheriting the default.
2. Review from the library selects outstanding repairs, preferring the default over per-pack alternatives. A local repair selects that instance. A standalone script action selects only the script. Include and lock required installation when a command needs it. Changes not selected stay available. No writes before confirmation.
3. Disabling protection is a separate confirmation for one instance, not a repair checkbox. Clear its command, preserving permissions. When setting or clearing a local command on an inheriting instance, enable overrides and copy Prism’s current global hooks, replacing dormant hooks. Warn that future global hook edits won’t reach it.
4. Review while Prism is running, but refuse confirmation and command Undo until it closes. Recheck the plan before writing. Migrate grants to settings before removing flags, then install the script, update Prism’s default and edit individual files. A settings failure stops the run. Report individual file failures, and keep a one-time `.prism-sandbox.bak` beside changed Prism files.
5. Show failures first, then changes and an untouched count. Reopen the last result until quitting or the next run. Undo restores previous command and override lines, including hooks, skipping and reporting files changed since the run. It leaves installed scripts and migrated settings in place.
