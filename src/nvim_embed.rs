//! A real `nvim --embed` process rendered by the web studio.
//!
//! Neovim speaks msgpack-RPC over stdio. Redraw batches are forwarded to the browser as JSON
//! through a long-polled queue, and keyboard/mouse input travels the other way.
//!
//! The editor can run shell commands, so callers must authenticate every request
//! (see `web::nvim_request_allowed`).

use std::collections::VecDeque;
use std::fs;
use std::io::{BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

use anyhow::{Context, Result};
use rmpv::Value;
use serde::Deserialize;
use serde_json::Value as Json;

const INIT_LUA: &str = include_str!("../web/nvim/init.lua");
const PROJECT: [(&str, &str); 5] = [
    ("src/palette.rs", include_str!("../web/nvim/project/src/palette.rs")),
    ("src/canvas.tsx", include_str!("../web/nvim/project/src/canvas.tsx")),
    ("studio.lua", include_str!("../web/nvim/project/studio.lua")),
    ("changes.diff", include_str!("../web/nvim/project/changes.diff")),
    ("README.md", include_str!("../web/nvim/project/README.md")),
];

const POLL_TIMEOUT: Duration = Duration::from_secs(20);
/// Batches kept for a page that stopped polling before the queue is declared stale.
const MAX_QUEUED: usize = 4096;

#[derive(Debug, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum InputEvent {
    Keys {
        keys: String,
    },
    Paste {
        text: String,
    },
    Mouse {
        button: String,
        action: String,
        modifier: String,
        row: i64,
        col: i64,
    },
    Resize {
        cols: u16,
        rows: u16,
    },
}

pub enum Poll {
    Events(Vec<Json>),
    /// Another page attached, or this one fell too far behind.
    Superseded,
    Exited,
}

#[derive(Default)]
struct QueueState {
    epoch: u64,
    running: bool,
    batches: VecDeque<Json>,
}

#[derive(Default)]
struct Queue {
    state: Mutex<QueueState>,
    ready: Condvar,
}

struct Session {
    child: Child,
    stdin: ChildStdin,
    dir: PathBuf,
}

impl Session {
    fn notify(&mut self, method: &str, params: Vec<Value>) -> Result<()> {
        let msg = Value::Array(vec![2.into(), method.into(), Value::Array(params)]);
        let mut bytes = Vec::new();
        rmpv::encode::write_value(&mut bytes, &msg)?;
        self.stdin.write_all(&bytes)?;
        self.stdin.flush().context("neovim closed its input")
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        let _ = fs::remove_dir_all(&self.dir);
    }
}

#[derive(Default)]
pub struct NvimEmbed {
    session: Mutex<Option<Session>>,
    queue: Mutex<Arc<Queue>>,
}

impl NvimEmbed {
    pub fn is_installed() -> bool {
        Command::new("nvim")
            .arg("--version")
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|s| s.success())
    }

    /// Attach a page, starting Neovim if needed. Returns the epoch the page must poll with.
    pub fn open(&self, cols: u16, rows: u16, theme_lua: &str) -> Result<u64> {
        let (cols, rows) = clamp_size(cols, rows);
        let mut guard = self.session.lock().unwrap();

        let running = self.current_queue().state.lock().unwrap().running;
        let reattach = running && guard.is_some();
        if !reattach {
            *guard = None;
            let (session, stdout) = spawn(theme_lua)?;
            *guard = Some(session);
            let previous_epoch = self.current_queue().state.lock().unwrap().epoch;
            let queue = Arc::new(Queue::default());
            {
                let mut state = queue.state.lock().unwrap();
                state.running = true;
                state.epoch = previous_epoch;
            }
            *self.queue.lock().unwrap() = Arc::clone(&queue);
            std::thread::spawn(move || read_redraws(stdout, &queue));
        }

        let queue = self.current_queue();
        let epoch = {
            let mut state = queue.state.lock().unwrap();
            state.epoch += 1;
            state.batches.clear();
            state.epoch
        };
        queue.ready.notify_all();

        let session = guard.as_mut().context("neovim is not running")?;
        if reattach {
            session.notify("nvim_ui_detach", vec![])?;
        }
        let options = Value::Map(vec![
            ("rgb".into(), true.into()),
            ("ext_linegrid".into(), true.into()),
        ]);
        session.notify("nvim_ui_attach", vec![cols.into(), rows.into(), options])?;
        Ok(epoch)
    }

    /// Wait for the next redraw batches.
    pub fn poll(&self, epoch: u64) -> Poll {
        let queue = self.current_queue();
        let state = queue.state.lock().unwrap();
        let (mut state, _) = queue
            .ready
            .wait_timeout_while(state, POLL_TIMEOUT, |s| {
                s.epoch == epoch && s.running && s.batches.is_empty()
            })
            .unwrap();
        if state.epoch != epoch {
            return Poll::Superseded;
        }
        if state.batches.is_empty() && !state.running {
            return Poll::Exited;
        }
        Poll::Events(state.batches.drain(..).collect())
    }

    pub fn input(&self, events: Vec<InputEvent>) -> Result<()> {
        let mut guard = self.session.lock().unwrap();
        let Some(session) = guard.as_mut() else {
            return Ok(());
        };
        for event in events {
            match event {
                InputEvent::Keys { keys } => session.notify("nvim_input", vec![keys.into()])?,
                InputEvent::Paste { text } => {
                    session.notify("nvim_paste", vec![text.into(), true.into(), (-1).into()])?;
                }
                InputEvent::Mouse {
                    button,
                    action,
                    modifier,
                    row,
                    col,
                } => session.notify(
                    "nvim_input_mouse",
                    vec![
                        button.into(),
                        action.into(),
                        modifier.into(),
                        0.into(),
                        row.into(),
                        col.into(),
                    ],
                )?,
                InputEvent::Resize { cols, rows } => {
                    let (cols, rows) = clamp_size(cols, rows);
                    session.notify("nvim_ui_try_resize", vec![cols.into(), rows.into()])?;
                }
            }
        }
        Ok(())
    }

    /// Apply the exported colorscheme to the running editor. A closed editor is not an error.
    pub fn apply_theme(&self, theme_lua: &str) {
        let mut guard = self.session.lock().unwrap();
        if let Some(session) = guard.as_mut() {
            let _ = session.notify("nvim_exec_lua", vec![theme_lua.into(), Value::Array(vec![])]);
        }
    }

    fn current_queue(&self) -> Arc<Queue> {
        Arc::clone(&self.queue.lock().unwrap())
    }
}

fn clamp_size(cols: u16, rows: u16) -> (u16, u16) {
    (cols.clamp(20, 500), rows.clamp(6, 200))
}

fn spawn(theme_lua: &str) -> Result<(Session, ChildStdout)> {
    let dir = create_private_dir()?;
    let project = dir.join("tempera-demo");
    for (path, text) in PROJECT {
        let target = project.join(path);
        fs::create_dir_all(target.parent().unwrap_or(&project))?;
        fs::write(target, text)?;
    }
    let init = dir.join("init.lua");
    let theme = dir.join("theme.lua");
    fs::write(&init, INIT_LUA)?;
    fs::write(&theme, theme_lua)?;

    // `--clean` and the private XDG directories keep the user's own setup out of the preview.
    // The runtime directory also hides this instance from `discover_nvim_sockets`.
    let mut child = Command::new("nvim")
        .args(["--embed", "--clean", "-n", "-i", "NONE", "-u"])
        .arg(&init)
        .args(["src/palette.rs", "src/canvas.tsx", "studio.lua", "changes.diff"])
        .current_dir(&project)
        .env("TEMPERA_THEME", &theme)
        .env("XDG_CONFIG_HOME", dir.join("config"))
        .env("XDG_DATA_HOME", dir.join("data"))
        .env("XDG_STATE_HOME", dir.join("state"))
        .env("XDG_CACHE_HOME", dir.join("cache"))
        .env("XDG_RUNTIME_DIR", &dir)
        .env_remove("NVIM")
        .env_remove("NVIM_LISTEN_ADDRESS")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .context("could not start nvim")?;

    let stdin = child.stdin.take().context("nvim has no stdin")?;
    let stdout = child.stdout.take().context("nvim has no stdout")?;
    Ok((Session { child, stdin, dir }, stdout))
}

fn create_private_dir() -> Result<PathBuf> {
    let dir = std::env::temp_dir().join(format!("tempera-{}", random_token()));
    let mut builder = fs::DirBuilder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    create_dir(&builder, &dir)?;
    Ok(dir)
}

fn create_dir(builder: &fs::DirBuilder, dir: &Path) -> Result<()> {
    builder
        .create(dir)
        .with_context(|| format!("could not create {}", dir.display()))
}

/// 128 unguessable bits, from the OS-seeded keys behind `RandomState`.
pub fn random_token() -> String {
    use std::hash::{BuildHasher, RandomState};
    let a = RandomState::new().hash_one(0x7465_6d70_u64);
    let b = RandomState::new().hash_one(0x6572_6121_u64);
    format!("{a:016x}{b:016x}")
}

fn read_redraws(stdout: ChildStdout, queue: &Queue) {
    let mut reader = BufReader::new(stdout);
    while let Ok(msg) = rmpv::decode::read_value(&mut reader) {
        let Value::Array(mut parts) = msg else {
            continue;
        };
        if parts.len() != 3 || parts[1].as_str() != Some("redraw") {
            continue;
        }
        let batch = to_json(parts.pop().unwrap_or(Value::Nil));
        let mut state = queue.state.lock().unwrap();
        if state.batches.len() >= MAX_QUEUED {
            state.batches.clear();
            state.epoch += 1;
        }
        state.batches.push_back(batch);
        drop(state);
        queue.ready.notify_all();
    }
    queue.state.lock().unwrap().running = false;
    queue.ready.notify_all();
}

fn to_json(value: Value) -> Json {
    match value {
        Value::Boolean(b) => b.into(),
        Value::Integer(i) => i
            .as_i64()
            .map(Json::from)
            .or_else(|| i.as_u64().map(Json::from))
            .unwrap_or(Json::Null),
        Value::F32(f) => f64::from(f).into(),
        Value::F64(f) => f.into(),
        Value::String(s) => String::from_utf8_lossy(s.as_bytes()).into_owned().into(),
        Value::Array(items) => Json::Array(items.into_iter().map(to_json).collect()),
        Value::Map(entries) => Json::Object(
            entries
                .into_iter()
                .filter_map(|(k, v)| Some((k.as_str()?.to_string(), to_json(v))))
                .collect(),
        ),
        // Buffer and window handles, which the renderer does not need.
        Value::Nil | Value::Binary(_) | Value::Ext(..) => Json::Null,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn redraw_values_convert_to_json() {
        let value = Value::Array(vec![
            "grid_line".into(),
            Value::Map(vec![("bold".into(), true.into())]),
            Value::Ext(0, vec![1]),
        ]);
        assert_eq!(
            to_json(value).to_string(),
            r#"["grid_line",{"bold":true},null]"#
        );
    }

    #[test]
    fn embedded_neovim_draws_edits_and_exits() {
        if !NvimEmbed::is_installed() {
            return;
        }
        let nvim = NvimEmbed::default();
        let epoch = nvim.open(100, 30, "vim.g.colors_name = 'x'").unwrap();
        assert!(wait_for(&nvim, epoch, "Pigment"), "sample file was not drawn");

        let keys = "ggOhello from the browser<Esc>".to_string();
        nvim.input(vec![InputEvent::Keys { keys }]).unwrap();
        assert!(wait_for(&nvim, epoch, "browser"), "typed text was not drawn");

        let next = nvim.open(90, 28, "").unwrap();
        assert!(matches!(nvim.poll(epoch), Poll::Superseded));
        assert!(wait_for(&nvim, next, "browser"), "reattach lost the buffer");

        let keys = "<Esc>:qa!<CR>".to_string();
        nvim.input(vec![InputEvent::Keys { keys }]).unwrap();
        while let Poll::Events(_) = nvim.poll(next) {}
        assert!(matches!(nvim.poll(next), Poll::Exited));
    }

    /// Cells arrive one character at a time, so join their text before searching.
    fn wait_for(nvim: &NvimEmbed, epoch: u64, needle: &str) -> bool {
        let mut text = String::new();
        let deadline = std::time::Instant::now() + Duration::from_secs(10);
        while std::time::Instant::now() < deadline {
            let Poll::Events(batches) = nvim.poll(epoch) else {
                return false;
            };
            for event in batches.iter().flat_map(|b| b.as_array().unwrap()) {
                if event[0] != "grid_line" {
                    continue;
                }
                for line in &event.as_array().unwrap()[1..] {
                    for cell in line[3].as_array().unwrap() {
                        text.push_str(cell[0].as_str().unwrap());
                    }
                }
            }
            if text.contains(needle) {
                return true;
            }
        }
        false
    }
}
