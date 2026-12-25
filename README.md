# tempera

A keyboard-first Neovim colorscheme design studio written in Rust, grounded in perceptual color science (**OKLCH**, **Oklab**, and **APCA**).

![A tempera theme in the Neovim preview](site/src/preview.png)

`tempera` treats a palette and a complete Neovim colorscheme as distinct layers: you sculpt 10 semantic pigments—either procedurally or distilled from an image's atmosphere—while the studio itself wears the live theme and previews real syntax, Tree-sitter captures, LSP diagnostics, diffs, floating hover windows, and terminal ANSI colors. When you like what you see, export a standalone `.lua` colorscheme with zero runtime dependencies.

## Features

- **Perceptual Color Engine (OKLCH + Oklab + APCA)**
  - Hue-preserving sRGB gamut mapping via chroma binary search (no muddy or hue-shifted RGB clipping).
  - APCA W3 (`0.0.98G-4g`) lightness solver guarantees legible body text, distinct syntax accents, and recessed-yet-readable comments across both dark and light polarities.
  - Candidate scoring evaluates 12 deterministic candidates per seed for contrast compliance, pairwise Oklab distinctness ($\Delta E_{\text{OK}}$), and chroma cohesion.
- **Two Creative Workflows**
  - **Procedural Harmonies**: `analogous`, `split-comp`, `triadic`, `warm-cool`, `mono-accent`, and `tetradic` — seeded and reproducible.
  - **Image-to-Mood Extraction**: Uses `okolors` (Oklab k-means quantization) to distill an image's neutral atmosphere and distinct chromatic anchors into a contrast-verified editor theme—not literal dominant-pixel RGB assignment.
- **Lock, Mutate & Explore**
  - Lock any pigment (`l`) and roll (`Space`) to rebuild the harmony *around* your favorite colors.
  - Direct OKLCH manipulation (`↑/↓` Lightness, `[/]` Chroma, `←/→` Hue) with live truecolor spectrum ribbons and instant `a` APCA contrast auto-snap.
  - 4-up **Variations Gallery** (`v`) where each candidate card renders in its own live palette.
  - Polarity flip (`t`) translating your palette cleanly between Dark and Light modes while preserving hue identity.
  - Full Undo/Redo history (`u` / `Ctrl+r`).
- **Single Source of Truth for Preview & Export**
  - Both the internal TUI code preview (`Rust`, `Lua`, `TypeScript/JSX`, `Diff & Surfaces`, plus toggleable LSP Hover/Pmenu float) and the exported Lua file compile from the same `ResolvedTheme` highlight table (Editor UI, Classic Syntax, Tree-sitter `@*`, LSP `@lsp.*`, Diagnostics, Diff/GitSigns, common plugins, and ANSI 0–15).
  - Safe export never silently overwrites existing files.
  - Optional live Neovim preview sync (`n` or `--nvim /path/to/nvim.sock`).

## Quick Start

```bash
# Terminal TUI studio
cargo run --release

# Web studio with a real Neovim preview
cargo run --release -- web --open
```

The public website lives in [`site/`](site/README.md). `tempera web` is the local version, for your own machine.

### Web studio

The web studio looks and works like a terminal program: framed panels for palettes, the whole theme, the ten colors and the selected color, all usable with the keyboard or the mouse. Press `?` for the keys, or hover over anything to see what it does. Seeds stay in the terminal studio.

The preview is a real `nvim --embed` running the exported colorscheme on a small demo project in a temporary folder. It uses its own settings and never loads or changes your Neovim configuration.

- It needs `nvim` on your `PATH`. Without it, you can still build and save a theme.
- Neovim can run shell commands, so the preview only works on a loopback address and each request needs a per-run token. With `--host 0.0.0.0` it is turned off.
- Browsers reserve `Ctrl+W`, `Ctrl+N` and `Ctrl+T`. Use `Space w` for window commands, and `Shift+Esc` to leave the editor.

### CLI Options

```bash
# Launch the browser studio on a custom port or with an initial seed/image
tempera web --port 4173 --open
tempera --seed 4f9a2c01 web
tempera --image ~/Pictures/atmosphere.jpg web

# Start TUI studio with a reproducible seed or harmony
tempera --seed 4f9a2c01 --harmony analogous

# Extract mood directly from an image
tempera --image ~/Pictures/atmosphere.jpg

# Live-sync changes into a running Neovim instance (works in both TUI and Web Studio!)
nvim --listen /tmp/nvim.sock
tempera --nvim /tmp/nvim.sock
tempera --nvim /tmp/nvim.sock web

# Headless non-interactive export
tempera export --seed 4f9a2c01 --name ember-slate --out ~/.config/nvim/colors/ember-slate.lua
tempera export --image photo.png --out -   # print Lua to stdout
```

## Terminal studio keymap

| Key | Action |
| --- | --- |
| `Space` | Roll a new contrast-scored theme (preserves locked pigments) |
| `v` | Open 4-up Variations Gallery (`1`–`4` adopt, `Space` reroll) |
| `j` / `k` | Select pigment on the bench |
| `l` / `L` | Lock/unlock selected pigment / unlock all |
| `↑` / `↓` | Adjust Lightness (`L`) of selected pigment |
| `[` / `]` | Adjust Chroma (`C`) of selected pigment |
| `←` / `→` | Rotate Hue (`H`) of selected pigment (`Shift` for ±15°) |
| `a` | Auto-snap selected pigment to target APCA `Lc` contrast |
| `g` | Jump to a seed or set exact `#rrggbb` on selected pigment |
| `m` / `M` | Cycle harmony strategy |
| `t` | Flip Dark / Light polarity |
| `(` / `)` | Tune global Chroma |
| `{` / `}` | Tune global Contrast |
| `w` / `W` | Tune neutral Warmth (cool slate ↔ warm umber/parchment) |
| `Tab` / `1`–`4` | Switch preview buffers (`palette.rs`, `studio.lua`, `canvas.tsx`, `inspect.diff`) |
| `p` | Toggle floating LSP Hover + Pmenu overlay |
| `i` / `X` | Load image for mood extraction / clear image mode |
| `e` | Export standalone Neovim `.lua` colorscheme (with overwrite guard) |
| `n` | Toggle live sync to running Neovim server |
| `u` / `Ctrl+r` | Undo / Redo |
| `y` | Yank selected pigment hex (OSC 52) |
| `?` / `q` | Help / Quit |

## Architecture

```text
src/
├── color/
│   ├── oklch.rs         # sRGB <-> Oklab <-> OKLCH, chroma gamut mapping, Oklab mixing
│   ├── contrast.rs      # APCA W3 (0.0.98G-4g), WCAG 2.1, APCA lightness solver
│   ├── harmony.rs       # 6 harmony strategies, lock-aware mutation, candidate scoring
│   ├── image_extract.rs # Oklab k-means mood extraction via okolors
│   ├── naming.rs        # Deterministic pigment+surface theme naming
│   └── rng.rs           # Reproducible SplitMix64 PRNG
├── theme/
│   ├── palette.rs       # 10 primary pigments + derived surfaces, diagnostics, diffs, ANSI 16
│   └── semantic.rs      # Single-source-of-truth ResolvedTheme highlight compiler
├── export/
│   ├── lua.rs           # Standalone Lua generator + safe overwrite protection
│   └── nvim_rpc.rs      # Optional live sync to running Neovim servers
├── nvim_embed.rs        # Embedded Neovim process for the web preview
├── web.rs               # Local HTTP server and JSON API
├── app/
│   ├── state.rs         # Studio state, history, variations, image discovery, export flow
│   └── input.rs         # Keyboard-first Vim-inspired input dispatch
└── ui/
    ├── render.rs        # Self-theming studio chrome & layout
    ├── bench.rs         # Swatch strip, live OKLCH spectrum ribbons, studio dials
    ├── preview.rs       # Multi-language Neovim viewport, diffs, diagnostics & float popup
    └── overlays.rs      # Variations gallery, image picker, export modal, seed/hex prompt, help
```

## License

Dual-licensed under [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), at your choice. The icon font in `site/src/fonts` keeps its own [license](site/src/fonts/OFL.txt).
