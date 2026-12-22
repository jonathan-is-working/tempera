//! Optional non-blocking live preview integration with a running Neovim server (`--listen`).

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result};

use super::lua::{render_lua, ExportMetadata};
use crate::theme::ResolvedTheme;

/// Discover candidate running Neovim RPC sockets (preferring `$NVIM` or `/run/user/<uid>/nvim.*`).
pub fn discover_nvim_sockets() -> Vec<PathBuf> {
    let mut found = Vec::new();
    if let Ok(env_sock) = std::env::var("NVIM") {
        let p = PathBuf::from(env_sock);
        if p.exists() {
            found.push(p);
        }
    }

    if let Ok(runtime_dir) = std::env::var("XDG_RUNTIME_DIR")
        && let Ok(entries) = fs::read_dir(runtime_dir)
    {
        for entry in entries.flatten() {
            let name = entry.file_name();
            let name_str = name.to_string_lossy();
            if name_str.starts_with("nvim.") {
                let p = entry.path();
                if !found.contains(&p) {
                    found.push(p);
                }
            }
        }
    }

    if let Ok(entries) = fs::read_dir("/tmp") {
        for entry in entries.flatten() {
            let p = entry.path();
            let name = entry.file_name();
            if name.to_string_lossy().starts_with("nvim")
                && p.is_dir()
                && let Ok(sub) = fs::read_dir(&p)
            {
                for s in sub.flatten() {
                    let sp = s.path();
                    if !found.contains(&sp) {
                        found.push(sp);
                    }
                }
            }
        }
    }

    found
}

/// Push the current live theme into a running Neovim instance via `--server` + `dofile(...)`.
/// Never modifies the user's `~/.config/nvim` — writes only to a temp preview file.
pub fn push_live_preview(
    socket: &Path,
    theme: &ResolvedTheme,
    meta: &ExportMetadata,
) -> Result<()> {
    let tmp_path = std::env::temp_dir().join("tempera-live-preview.lua");
    let lua = render_lua(theme, meta);
    fs::write(&tmp_path, lua).context("failed to write temp preview lua")?;

    let escaped = tmp_path.to_string_lossy().replace('\'', "''");
    let expr = format!("v:lua.dofile('{escaped}')");

    let status = Command::new("nvim")
        .arg("--server")
        .arg(socket)
        .arg("--remote-expr")
        .arg(&expr)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .context("failed to invoke nvim --server")?;

    if !status.success() {
        anyhow::bail!("nvim --server returned exit status {status}");
    }
    Ok(())
}
