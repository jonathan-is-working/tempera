<div align="center">

# 🎨 tempera

**Make a Neovim colorscheme you'll actually want to keep.**

[![CI](https://github.com/jonathan-is-working/tempera/actions/workflows/ci.yml/badge.svg)](https://github.com/jonathan-is-working/tempera/actions/workflows/ci.yml)
[![Rust 1.90+](https://img.shields.io/badge/Rust-1.90%2B-b7410e)](#quick-start)
[![License: MIT or Apache-2.0](https://img.shields.io/badge/license-MIT%20%2F%20Apache--2.0-blue)](#license)

Roll a palette, tweak it on real code, and take it home as one Lua file.
In your terminal or your browser.

![The web studio rolling new themes, dark and light, on Rust code in a live Neovim](assets/demo.gif)

</div>

## Features

- **Roll until it clicks** - press `Space` for a new theme, and lock the colors you love.
- **Turn a picture into a theme** - a favorite photo or wallpaper sets the mood you code in.
- **See it before you live with it** - watch your colors on real code in a real Neovim.
- **Take it home in one file** - drop it into Neovim, with no plugin to install.

## Quick Start

You need Git and [Rust](https://rustup.rs) 1.90 or later, plus `nvim` on your `PATH` for the web preview. There is no prebuilt binary yet, so build it. Tested on Linux only.

```sh
git clone https://github.com/jonathan-is-working/tempera.git
cd tempera
cargo install --locked --path .
tempera web --open
```

The studio opens in your browser: press `Space` and roll. Prefer the terminal? Run `tempera`.

[Guide](docs/guide.md) | [All keys](docs/keys.md)

## Contributing

Bug reports and pull requests are welcome. [CONTRIBUTING.md](CONTRIBUTING.md) has the checks to run and how the code is organized.

## License

[MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), at your option. The icon font in `site/src/fonts` keeps its own [license](site/src/fonts/OFL.txt).
