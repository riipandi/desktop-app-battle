# Themes

Shared design tokens for all bench apps (`--theme-file=<file>`). Same keys in every file: `colors`
(hex `#RRGGBB` or `#RRGGBBAA`; `accent: "system"` means use the macOS accent color and fall back to
`accent_fallback`), `font_size`, `spacing`, `radius`, `titlebar_height`, `row_height`, and the font
families (embedded Allo and Obel Mono). `motion` holds animation durations, easing, the button press
scale, and the tooltip delay (see `docs/design.md` "Motion").
