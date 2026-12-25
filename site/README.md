# tempera site

The public tempera website: a static page where anyone can make a Neovim colorscheme, try it, share it and download it.

- There is no server. The Rust color engine runs in the page as WebAssembly, and images never leave the visitor's computer.
- A shared link holds the whole theme after the `#`.
- The Neovim preview is CodeMirror with Vim keys, colored with the exported highlight groups.
- The icons in `src/fonts` are a small subset of JetBrainsMono Nerd Font. Its license is next to it.

## Build

You need Rust with the `wasm32-unknown-unknown` target, and Node.

```bash
rustup target add wasm32-unknown-unknown
npm install
npm start       # preview on http://127.0.0.1:4173
# writes dist/, ready for any static host
SITE_URL=https://example.org/tempera/ npm run build
```

The engine reuses `../src/color`, `../src/theme` and `../src/export/lua.rs`, so the site and the terminal studio always export the same file.
