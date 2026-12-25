# Contributing

## Report a problem

Open an issue with your operating system, your terminal or browser, the output of `nvim --version` and `tempera --version`, and the steps that show the problem. For a theme that looks wrong, add its seed or the exported Lua file.

## Check a change

Run these from the repository root:

```sh
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
```

If you changed `src/color`, `src/theme`, `src/export/lua.rs` or `site/`, also check the website. It needs Node and the WebAssembly target:

```sh
rustup target add wasm32-unknown-unknown
cargo test --locked --manifest-path site/engine/Cargo.toml
cd site
npm ci
npm run build
```

For a change in the interface, open it and look at both a dark and a light theme.

## How the code is organized

There are three interfaces and one color engine:

- **Terminal studio**: `src/app` holds the state and the keys, `src/ui` draws.
- **Web studio**: `src/web.rs` serves `web/` and a JSON API. `src/nvim_embed.rs` runs the Neovim used for the preview.
- **Website**: `site/engine` compiles the color engine to WebAssembly, and `site/src` is the page. Nothing runs on a server.
- **Engine**: `src/color` generates and corrects palettes, `src/theme` turns a palette into highlight groups, `src/export` writes the Lua file.

## Rules to keep

- Previews and exports use the same highlight groups, from `src/theme/semantic.rs`. Do not give a preview a color that the exported file does not have.
- The same seed and options always give the same theme.
- Exports never overwrite a file without `--force` or a confirmation.
- The exported file does not depend on tempera or on a plugin.
- The web preview never loads the user's Neovim configuration, and stays off when the server is not on a local address.
- On the website, pictures stay in the browser.

## Commits

Use `type(scope): description`, in English, for example `fix(export): keep the theme name`.

By contributing, you agree that your contributions are licensed under the project's terms (MIT OR Apache-2.0).
