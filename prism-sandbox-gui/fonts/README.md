# Bundled fonts

The app embeds these files, so it looks the same on every machine.

| File | Source | Licence |
| --- | --- | --- |
| `BricolageGrotesque-*.ttf` | [Bricolage Grotesque](https://github.com/ateliertriay/bricolage), weights 400, 600 and 800 | SIL OFL 1.1, `BricolageGrotesque-OFL.txt` |
| `JetBrainsMono-Medium.ttf` | [JetBrains Mono](https://github.com/JetBrains/JetBrainsMono), weight 500 | SIL OFL 1.1, `JetBrainsMono-OFL.txt` |
| `Lucide-subset.ttf` | [Lucide](https://lucide.dev) icon font 1.94.0, 24 icons | ISC, `Lucide-LICENSE.txt` |

The text fonts are fixed-weight cuts of the upstream variable fonts, reduced to
Latin, Latin-1, Latin Extended-A and common punctuation with
`fonttools varLib.instancer` and `pyftsubset`. Other scripts fall back to a
system font. An icon the app starts using must be added to the Lucide subset.
