# Guide

## Install and uninstall

Install as in the [README](../README.md#quick-start). This puts `tempera` in `~/.cargo/bin`. Check it:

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

The keys are in [keys.md](keys.md).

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

When you lock a color, the next roll rebuilds the rest around it. The theme file covers Tree-sitter, LSP, diagnostics, your terminal colors, Telescope, which-key and more. New themes aim for readable contrast from the start, and the preview shows errors and diffs.

## Limits

- Tested on Linux only.
- The web preview runs only on a local address, because Neovim can run shell commands. With `--host 0.0.0.0` the studio works, but without the preview.
- [`site/`](../site/README.md) is a version that runs entirely in the browser, with links to share a theme. It is not online yet. Its preview imitates Neovim.
