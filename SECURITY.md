# Security policy

## Report a vulnerability

Email [gh-vulnerability-report@burakbey.dev](mailto:gh-vulnerability-report@burakbey.dev). Please don't open a public issue or pull request for a sandbox escape before there is a fix.

Include what you can of:

- the Prism Sandbox version, and your distribution, kernel, GPU driver and compositor
- the pack's access settings, including any shared paths and Danger zone switches
- what a mod could reach or do, and the steps or code to reproduce it

Remove session tokens and other personal data from logs. Don't attach live malware; describe it or link to a public analysis.

## What counts

Report anything that lets a mod reach more of the computer than the pack's settings allow. For example:

- reading or writing files outside the sandbox
- getting past the self-check, the system call filter, or an **Offline** or **Muted** setting
- making the wrapper or the settings app write somewhere it shouldn't, or run a mod's code outside the sandbox

The [security model](docs/security.md#what-it-does-not-protect) lists known limits, such as a mod reading the Minecraft session token or damaging the pack's own worlds. Those are not vulnerabilities, but a way to make them worse is.

## Supported versions

Only the [latest release](https://github.com/BUR4KBEY/prism-launcher-sandboxing/releases/latest) gets security fixes.
