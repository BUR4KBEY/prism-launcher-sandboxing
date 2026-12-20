# Prism Sandbox settings app

The app controls the next game launch. It does not run a pack, inspect mods, or certify a running process. See DESIGN.md for the interface.

## Find a pack

Read Prism’s `instances` directory and `prismlauncher.cfg` on startup and focus. Sort names naturally and initially select the first pack needing attention, otherwise the first pack. Search names and folders, ignoring case. Ctrl+F opens search, Enter opens the selected result, Esc clears the query. An empty result must never leave an unrelated editor active.

- **All** includes unreadable instances. Show which file to check, not a repair that cannot work.
- **Online** finds instances configured for the sandbox with network access through settings or command flags. An unused stored permission does not qualify a pack running outside the sandbox. When turning Network off here, return to All and stay on the edited pack.
- **No sandbox** shows instances whose effective command is empty or runs something else. Keep them visible even when the user deliberately disabled sandboxing.

No instances: explain where Prism stores packs and how to create one. If Prism has never saved its settings, ask the user to start and close it first. If configured, offer to set up the sandbox even before creating a pack.

The library offers session zoom from 70% to 150% in 10% steps (Ctrl++ / Ctrl+- / Ctrl+0). Narrow windows alternate between library and editor.

## Choose access

Read `instances.json` under `$XDG_CONFIG_HOME/prism-sandbox` or `~/.config/prism-sandbox`. Keys are instance folder names. Each entry has exactly three booleans: `keep_saves`, `online`, `audio`. Missing entries grant none. Launch flags add access to the stored settings; a switch or profile cannot revoke a flag. Explain where it comes from and offer migration.

- Locked down grants none. Game and mod settings still persist after normal exit.
- Singleplayer keeps worlds and enables audio, including microphone access.
- Multiplayer also shares the network, including local services. A mod can send out the session token.
- Individual changes can produce a Custom profile. Disabling saves hides existing worlds on the next launch; it does not delete them. New disposable worlds disappear on exit.

Write permissions immediately and atomically, removing all-false entries. Update the display only after success. Show the change, next-launch timing and one level of Undo (also Ctrl+Z outside search), until the next edit or selection. Don’t overwrite external changes: compare before writing and reload instead. Offer retry on a failed save. Preserve settings for removed folders unless the user confirms cleanup in Details.

Invalid settings block permission and Prism changes. Show the error and offer to copy the path or reset with confirmation. Reset moves the original to a unique timestamped backup. Commands outside the sandbox still run outside it. Unreadable Prism files and unsupported home paths get actionable errors.

## Change Prism

Prism’s `WrapperCommand` determines whether each pack uses the sandbox, not the existence of stored permissions. Use the instance command only when `OverrideCommands` is on. Warn about custom pre-launch and post-exit commands outside the sandbox. Show a missing, non-executable or outdated script rather than claiming verified protection.

1. Plan installation or update of the bundled `~/.local/bin/prism-sandbox`, Prism’s default command, individual commands, and migration of command flags. Show the files, before and after values, side effects, and names of instances inheriting the default.
2. Review from the library selects outstanding repairs, preferring the default over per-pack alternatives. A local repair selects that instance. A standalone script action selects only the script. Include and lock required installation when a command needs it. Changes not selected stay available. No writes before confirmation.
3. Disabling protection is a separate confirmation for one instance, not a repair checkbox. Clear its command, preserving permissions. When setting or clearing a local command on an inheriting instance, enable overrides and copy Prism’s current global hooks, replacing dormant hooks. Warn that future global hook edits won’t reach it.
4. Review while Prism is running, but refuse confirmation and command Undo until it closes. Recheck the plan before writing. Migrate grants to settings before removing flags, then install the script, update Prism’s default and edit individual files. A settings failure stops the run. Report individual file failures, and keep a one-time `.prism-sandbox.bak` beside changed Prism files.
5. Show failures first, then changes and an untouched count. Reopen the last result until quitting or the next run. Undo restores previous command and override lines, including hooks, skipping and reporting files changed since the run. It leaves installed scripts and migrated settings in place.
