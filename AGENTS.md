# Agent rules

- Protect the host computer from malicious Minecraft mods, not the instance from its own mods. Packs keep worlds, network and sound by default so most work out of the box; every other access is off until the user turns it on. SandboxCheck is an optional alarm, never part of the security boundary.

- Before any change to the settings app (`prism-sandbox-gui/`), read `DESIGN.md` and `SPEC.md` and follow them.
- A change that departs from either file updates that file in the same commit.
