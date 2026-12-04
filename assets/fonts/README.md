# Embedded fonts

Shared by all bench apps. Embed with `include_bytes!`; do not load from disk at
runtime. Both fonts are licensed under SIL OFL 1.1 (see `OFL.txt` in each folder).

| Folder       | Font                                               | Version | Files                                             |
| ------------ | -------------------------------------------------- | ------- | ------------------------------------------------- |
| `allo/`      | [Allo](https://allo.joshpuckett.me/) (sans)        | 1.2.3   | Regular/Medium/Bold `.otf` (CFF), variable `.ttf` |
| `obel-mono/` | [Obel Mono](https://typographic.systems/obel-mono) | 1.004   | Regular/Medium/Bold static `.ttf`                 |

Allo ships static weights only as CFF-based `.otf`. If a framework's text
stack cannot load CFF outlines, use `AlloVariable.ttf` instead and record that
in `docs/research/<key>.md`. Checksums: `SHA256SUMS`.
