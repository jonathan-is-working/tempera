<div align="center">

# 🎨 tempera

**Make a Neovim colorscheme you'll actually want to keep.**

[![CI](https://github.com/jonathan-is-working/tempera/actions/workflows/ci.yml/badge.svg)](https://github.com/jonathan-is-working/tempera/actions/workflows/ci.yml)
[![Rust 1.90+](https://img.shields.io/badge/Rust-1.90%2B-b7410e)](#install)
[![License: MIT or Apache-2.0](https://img.shields.io/badge/license-MIT%20%2F%20Apache--2.0-blue)](#license)

Roll a palette, tweak it on real code, and take it home as one Lua file.
In your terminal or your browser.

![The web studio rolling new themes, dark and light, on Rust code in a live Neovim](assets/demo.gif)

</div>

## Features

- **Roll until it clicks.** Press `Space` for a whole new theme. Lock the colors you love, and the rest is rebuilt around them.
- **Turn a picture into a theme.** Feed it a photo, a wallpaper or an album cover, and code inside its mood.
- **See it before you live with it.** Every change shows up in a real Neovim, on real code, with errors and diffs. New themes aim for readable contrast from the start.
- **Export once, use it everywhere.** One Lua file, no plugin to install. It covers Tree-sitter, LSP, diagnostics, your terminal colors, Telescope, which-key and more.

## Install

You need Git and [Rust](https://rustup.rs) 1.90 or later. The web studio also needs `nvim` on your `PATH` for its preview. There is no prebuilt binary yet, so build it:

```sh
git clone https://github.com/jonathan-is-working/tempera.git
cd tempera
cargo install --locked --path .
```

This puts `tempera` in `~/.cargo/bin`. Check it:

```sh
tempera --version
```

```text
tempera 0.1.0
```

`cargo uninstall tempera` removes it. Themes you exported stay in your Neovim `colors` folder.

## Your first theme, in one command

```sh
tempera export --seed 4f9a2c01 --name ember-slate
```

This writes `~/.config/nvim/colors/ember-slate.lua` on Linux and prints the path. In Neovim, use it with:

```vim
:colorscheme ember-slate
```

An existing file is never replaced unless you add `--force`. To print the Lua instead of saving it, add `--out -`.

## Now make it yours

### In the browser

```sh
tempera web --open
```

The studio opens on `http://127.0.0.1:4173` and runs until you press `Ctrl+C`. Use the mouse or the keyboard; `?` lists the keys. The preview is a real Neovim on a small demo project. It does not load or change your configuration.

If the port is taken, choose another one with `--port <PORT>`.

### In the terminal

```sh
tempera
```

| Key | Action |
| :--- | :--- |
| `Space` | Roll a new theme, keeping locked colors |
| `j` / `k` | Select a color |
| `l` | Lock or unlock it |
| `↑` `↓`, `[` `]`, `←` `→` | Change its lightness, intensity, hue |
| `t` | Switch dark and light |
| `i` | Start from a picture |
| `u` / `Ctrl+r` | Undo, redo |
| `e` | Export |
| `?` / `q` | Help, quit |

[All keys](docs/keys.md)

### From a picture, or in a Neovim you already use

```sh
tempera --image <PICTURE> web
```

`<PICTURE>` is a PNG, JPEG, WebP, BMP or GIF file. Without `web`, the terminal studio opens instead.

To recolor a running Neovim as you edit, start it with `nvim --listen /tmp/nvim.sock`, then run in another terminal:

```sh
tempera --nvim /tmp/nvim.sock
```

`tempera --help` and `tempera export --help` list every option.

## Limits

- Tested on Linux only.
- The web preview runs only on a local address, because Neovim can run shell commands. With `--host 0.0.0.0` the studio works, but without the preview.
- [`site/`](site/README.md) is a version that runs entirely in the browser, with links to share a theme. It is not online yet. Its preview imitates Neovim.

## Contributing

Bug reports and pull requests are welcome. [CONTRIBUTING.md](CONTRIBUTING.md) has the checks to run and how the code is organized.

## License

[MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), at your option. The icon font in `site/src/fonts` keeps its own [license](site/src/fonts/OFL.txt).
