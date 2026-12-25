//! Local-first HTTP + JSON API server powering the `tempera web` browser studio.
//!
//! Shares the exact same `AppState`, OKLCH/APCA engine, `okolors` image extractor,
//! `ResolvedTheme` compiler, standalone Lua exporter, and Neovim RPC sync as the TUI.

use std::fs;
use std::io::Read;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use tiny_http::{Header, Method, Request, Response, Server, StatusCode};

use crate::app::state::VariationCard;
use crate::app::AppState;
use crate::color::harmony::HarmonyStrategy;
use crate::color::image_extract::analyze_image_bytes;
use crate::color::naming::sanitize_scheme_name;
use crate::color::{apca_lc, wcag_contrast, Oklch, Rgb};
use crate::export::lua::{default_export_path, next_available_path, render_lua, write_lua_file};
use crate::export::nvim_rpc::discover_nvim_sockets;
use crate::nvim_embed::{random_token, InputEvent, NvimEmbed, Poll};
use crate::theme::{DerivedPalette, TokenRole};

const EMBED_HTML: &str = include_str!("../web/index.html");
const EMBED_CSS: &str = include_str!("../web/styles.css");
const EMBED_JS: &str = include_str!("../web/app.js");
const EMBED_NVIM_JS: &str = include_str!("../web/nvim.js");

const TOKEN_PLACEHOLDER: &str = "{{TEMPERA_TOKEN}}";

pub struct WebServerConfig {
    pub host: String,
    pub port: u16,
    pub dev_dir: Option<PathBuf>,
    pub open_browser: bool,
}

/// Access rules for the embedded Neovim, which can run shell commands.
struct NvimAccess {
    /// `None` when the preview is off: Neovim is missing or the server is reachable from the network.
    token: Option<String>,
}

struct Studio {
    shared: Mutex<SharedStudio>,
    nvim: NvimEmbed,
    access: NvimAccess,
    dev_dir: Option<PathBuf>,
}

struct SharedStudio {
    app: AppState,
    last_variations: Vec<VariationCard>,
}

pub fn run_web_server(app: AppState, cfg: WebServerConfig) -> Result<()> {
    let bind_addr = format!("{}:{}", cfg.host, cfg.port);
    let server = Server::http(&bind_addr)
        .map_err(|e| anyhow::anyhow!("failed to bind web studio on http://{bind_addr}: {e}"))?;

    let url = format!("http://{bind_addr}");
    eprintln!("◆ tempera web studio listening on {url}");
    if cfg.dev_dir.is_some() {
        eprintln!("  (dev mode: reading static assets live from ./web)");
    }
    eprintln!("  Press Ctrl+C to stop.");

    if cfg.open_browser {
        let _ = open_in_browser(&url);
    }

    let local_only = is_loopback(&cfg.host);
    if !local_only {
        eprintln!("  Neovim preview is off: it is only available on a loopback address.");
    }
    let token = (local_only && NvimEmbed::is_installed()).then(random_token);

    let studio = Arc::new(Studio {
        shared: Mutex::new(SharedStudio {
            app,
            last_variations: Vec::new(),
        }),
        nvim: NvimEmbed::default(),
        access: NvimAccess { token },
        dev_dir: cfg.dev_dir,
    });

    // One thread per request, because the Neovim event route holds its request open.
    for request in server.incoming_requests() {
        let studio = Arc::clone(&studio);
        std::thread::spawn(move || {
            if let Err(err) = handle_request(request, &studio) {
                eprintln!("web error: {err}");
            }
        });
    }

    Ok(())
}

fn is_loopback(host: &str) -> bool {
    let host = host.trim_start_matches('[').trim_end_matches(']');
    host == "localhost"
        || host
            .parse::<std::net::IpAddr>()
            .is_ok_and(|ip| ip.is_loopback())
}

fn header<'a>(req: &'a Request, name: &'static str) -> Option<&'a str> {
    req.headers()
        .iter()
        .find(|h| h.field.equiv(name))
        .map(|h| h.value.as_str())
}

/// The `Host` a browser sent must be a loopback name, which defeats DNS rebinding.
fn has_loopback_host(host_header: Option<&str>) -> bool {
    host_header.is_some_and(|value| {
        let host = value
            .rsplit_once(':')
            .filter(|(_, port)| port.chars().all(|c| c.is_ascii_digit()))
            .map_or(value, |(host, _)| host);
        is_loopback(host)
    })
}

fn nvim_request_allowed(access: &NvimAccess, host: Option<&str>, token: Option<&str>) -> bool {
    access.token.is_some() && has_loopback_host(host) && token == access.token.as_deref()
}

fn open_in_browser(url: &str) -> Result<()> {
    #[cfg(target_os = "macos")]
    let mut cmd = {
        let mut c = std::process::Command::new("open");
        c.arg(url);
        c
    };
    #[cfg(target_os = "linux")]
    let mut cmd = {
        let mut c = std::process::Command::new("xdg-open");
        c.arg(url);
        c
    };
    #[cfg(target_os = "windows")]
    let mut cmd = {
        let mut c = std::process::Command::new("cmd");
        c.args(["/C", "start", url]);
        c
    };
    let _ = cmd
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn();
    Ok(())
}

fn handle_request(
    mut req: Request,
    studio: &Studio,
) -> Result<()> {
    let shared = &studio.shared;
    let dev_dir = studio.dev_dir.as_deref();
    let method = req.method().clone();
    let url = req.url().split('?').next().unwrap_or("/").to_string();

    match (method, url.as_str()) {
        (Method::Get, "/" | "/index.html") => {
            let token = studio
                .access
                .token
                .as_deref()
                .filter(|_| has_loopback_host(header(&req, "Host")))
                .unwrap_or("");
            let body = load_asset(dev_dir, "index.html", EMBED_HTML)
                .replace(TOKEN_PLACEHOLDER, token);
            send_bytes(req, 200, "text/html; charset=utf-8", body.into_bytes())
        }
        (Method::Get, "/styles.css") => {
            let body = load_asset(dev_dir, "styles.css", EMBED_CSS);
            send_bytes(req, 200, "text/css; charset=utf-8", body.into_bytes())
        }
        (Method::Get, "/app.js") => {
            let body = load_asset(dev_dir, "app.js", EMBED_JS);
            send_bytes(
                req,
                200,
                "application/javascript; charset=utf-8",
                body.into_bytes(),
            )
        }
        (Method::Get, "/nvim.js") => {
            let body = load_asset(dev_dir, "nvim.js", EMBED_NVIM_JS);
            send_bytes(
                req,
                200,
                "application/javascript; charset=utf-8",
                body.into_bytes(),
            )
        }
        (Method::Post, path) if path.starts_with("/api/nvim/") => {
            let allowed = nvim_request_allowed(
                &studio.access,
                header(&req, "Host"),
                header(&req, "X-Tempera-Token"),
            );
            if !allowed {
                return send_error(req, 403, "Neovim preview is not available");
            }
            handle_nvim_request(req, studio, path)
        }
        (Method::Get, "/api/state") => {
            let guard = shared.lock().unwrap();
            let payload = serialize_state(&guard.app);
            send_json(req, 200, &payload)
        }
        (Method::Post, "/api/roll") => {
            let mut guard = shared.lock().unwrap();
            guard.app.roll_new();
            let payload = serialize_state(&guard.app);
            studio.nvim.apply_theme(&payload.lua);
            send_json(req, 200, &payload)
        }
        (Method::Post, "/api/action") => {
            let body = read_body_string(&mut req)?;
            let action: ApiAction = match serde_json::from_str(&body) {
                Ok(a) => a,
                Err(e) => return send_error(req, 400, &format!("invalid action JSON: {e}")),
            };
            let mut guard = shared.lock().unwrap();
            if let Err(e) = apply_action(&mut guard.app, action) {
                return send_error(req, 400, &e.to_string());
            }
            let payload = serialize_state(&guard.app);
            studio.nvim.apply_theme(&payload.lua);
            send_json(req, 200, &payload)
        }
        (Method::Post, "/api/variations") => {
            let mut guard = shared.lock().unwrap();
            let mut cards = vec![guard.app.current_as_card()];
            cards.extend(guard.app.generate_variation_cards().into_iter().skip(1));
            let dto: Vec<VariationDto> = cards.iter().map(serialize_variation).collect();
            guard.last_variations = cards;
            send_json(req, 200, &dto)
        }
        (Method::Post, "/api/adopt-variation") => {
            let body = read_body_string(&mut req)?;
            #[derive(Deserialize)]
            struct AdoptReq {
                index: usize,
            }
            let parsed: AdoptReq = match serde_json::from_str(&body) {
                Ok(v) => v,
                Err(e) => return send_error(req, 400, &format!("invalid JSON: {e}")),
            };
            let mut guard = shared.lock().unwrap();
            let chosen = guard.last_variations.get(parsed.index).cloned();
            let Some(card) = chosen else {
                return send_error(req, 400, "variation index out of range");
            };
            guard.app.adopt_variation_card(card);
            let payload = serialize_state(&guard.app);
            studio.nvim.apply_theme(&payload.lua);
            send_json(req, 200, &payload)
        }
        (Method::Post, "/api/image") => {
            let filename = req
                .headers()
                .iter()
                .find(|h| h.field.equiv("X-Filename"))
                .map(|h| h.value.as_str().to_string())
                .unwrap_or_else(|| "uploaded-image.png".to_string());

            let mut bytes = Vec::new();
            req.as_reader()
                .take(20 * 1024 * 1024) // 20 MB cap
                .read_to_end(&mut bytes)
                .context("failed to read uploaded image bytes")?;

            let mood = match analyze_image_bytes(filename, &bytes) {
                Ok(m) => m,
                Err(e) => return send_error(req, 400, &e.to_string()),
            };

            let mut guard = shared.lock().unwrap();
            guard.app.apply_image_mood(mood);
            let payload = serialize_state(&guard.app);
            studio.nvim.apply_theme(&payload.lua);
            send_json(req, 200, &payload)
        }
        (Method::Post, "/api/export") => {
            let body = read_body_string(&mut req)?;
            #[derive(Deserialize)]
            struct ExportReq {
                name: Option<String>,
                force: Option<bool>,
                unique: Option<bool>,
            }
            let parsed: ExportReq = serde_json::from_str(&body).unwrap_or(ExportReq {
                name: None,
                force: Some(false),
                unique: Some(false),
            });

            let mut guard = shared.lock().unwrap();
            if let Some(ref custom) = parsed.name
                && !custom.trim().is_empty()
            {
                guard.app.set_custom_name(custom);
            }
            let mut target = default_export_path(&guard.app.name);
            if parsed.unique.unwrap_or(false) && target.exists() {
                target = next_available_path(&target);
                if let Some(stem) = target.file_stem() {
                    guard.app.set_custom_name(&stem.to_string_lossy());
                }
            }
            let force = parsed.force.unwrap_or(false);
            if target.exists() && !force {
                #[derive(Serialize)]
                struct ConflictResp {
                    ok: bool,
                    conflict: bool,
                    path: String,
                    suggested_name: String,
                    message: String,
                }
                let unique = next_available_path(&target);
                let suggested = unique
                    .file_stem()
                    .map(|s| s.to_string_lossy().into_owned())
                    .unwrap_or_else(|| format!("{}-2", guard.app.name));
                return send_json(
                    req,
                    409,
                    &ConflictResp {
                        ok: false,
                        conflict: true,
                        path: target.display().to_string(),
                        suggested_name: suggested,
                        message: format!(
                            "Refusing to silently overwrite existing '{}'. Confirm overwrite or choose a unique name.",
                            target.display()
                        ),
                    },
                );
            }

            let meta = guard.app.export_metadata();
            if let Err(e) = write_lua_file(&target, &guard.app.theme, &meta, force) {
                return send_error(req, 500, &e.to_string());
            }

            #[derive(Serialize)]
            struct ExportOk {
                ok: bool,
                path: String,
                name: String,
                command: String,
                state: StudioStateDto,
            }
            let name = sanitize_scheme_name(&guard.app.name);
            let resp = ExportOk {
                ok: true,
                path: target.display().to_string(),
                command: format!(":colorscheme {name}"),
                name,
                state: serialize_state(&guard.app),
            };
            send_json(req, 200, &resp)
        }
        _ => send_error(req, 404, "not found"),
    }
}

fn handle_nvim_request(mut req: Request, studio: &Studio, path: &str) -> Result<()> {
    #[derive(Deserialize)]
    struct OpenReq {
        cols: u16,
        rows: u16,
    }
    #[derive(Deserialize)]
    struct PollReq {
        epoch: u64,
    }

    let body = read_body_string(&mut req)?;
    match path {
        "/api/nvim/open" => {
            let Ok(size) = serde_json::from_str::<OpenReq>(&body) else {
                return send_error(req, 400, "invalid size");
            };
            // Hold the studio lock so a theme change cannot slip in while Neovim starts.
            let guard = studio.shared.lock().unwrap();
            let lua = render_lua(&guard.app.theme, &guard.app.export_metadata());
            match studio.nvim.open(size.cols, size.rows, &lua) {
                Ok(epoch) => send_json(req, 200, &serde_json::json!({ "epoch": epoch })),
                Err(e) => send_error(req, 500, &e.to_string()),
            }
        }
        "/api/nvim/poll" => {
            let Ok(poll) = serde_json::from_str::<PollReq>(&body) else {
                return send_error(req, 400, "invalid epoch");
            };
            let reply = match studio.nvim.poll(poll.epoch) {
                Poll::Events(batches) => serde_json::json!({ "batches": batches }),
                Poll::Superseded => serde_json::json!({ "closed": "superseded" }),
                Poll::Exited => serde_json::json!({ "closed": "exited" }),
            };
            send_json(req, 200, &reply)
        }
        "/api/nvim/input" => {
            let Ok(events) = serde_json::from_str::<Vec<InputEvent>>(&body) else {
                return send_error(req, 400, "invalid input");
            };
            // Neovim may have just quit; the poll route reports that.
            let _ = studio.nvim.input(events);
            send_json(req, 200, &serde_json::json!({ "ok": true }))
        }
        _ => send_error(req, 404, "not found"),
    }
}

fn load_asset(dev_dir: Option<&std::path::Path>, file: &str, fallback: &'static str) -> String {
    if let Some(dir) = dev_dir
        && let Ok(text) = fs::read_to_string(dir.join(file))
    {
        return text;
    }
    fallback.to_string()
}

fn read_body_string(req: &mut Request) -> Result<String> {
    let mut s = String::new();
    req.as_reader()
        .take(512 * 1024)
        .read_to_string(&mut s)
        .context("failed to read request body")?;
    Ok(s)
}

fn send_bytes(req: Request, status: u16, content_type: &str, body: Vec<u8>) -> Result<()> {
    let header = Header::from_bytes("Content-Type", content_type)
        .map_err(|_| anyhow::anyhow!("invalid header"))?;
    let cache = Header::from_bytes("Cache-Control", "no-store")
        .map_err(|_| anyhow::anyhow!("invalid header"))?;
    let resp = Response::from_data(body)
        .with_status_code(StatusCode(status))
        .with_header(header)
        .with_header(cache);
    req.respond(resp).context("failed to send HTTP response")
}

fn send_json<T: Serialize>(req: Request, status: u16, payload: &T) -> Result<()> {
    let body = serde_json::to_vec(payload)?;
    send_bytes(req, status, "application/json; charset=utf-8", body)
}

fn send_error(req: Request, status: u16, msg: &str) -> Result<()> {
    #[derive(Serialize)]
    struct ErrObj<'a> {
        ok: bool,
        error: &'a str,
    }
    send_json(req, status, &ErrObj { ok: false, error: msg })
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum ApiAction {
    SetHarmony { strategy: String },
    TogglePolarity,
    ToggleLock { role: String },
    UnlockAll,
    SetTokenOklch {
        role: String,
        l: f64,
        c: f64,
        h: f64,
        #[serde(default = "default_true")]
        commit: bool,
    },
    SetTokenHex { role: String, hex: String },
    AutoContrast { role: String },
    SetDials {
        chroma: f64,
        contrast: f64,
        warmth: f64,
        #[serde(default = "default_true")]
        commit: bool,
    },
    SetSeed { seed: String },
    SetName { name: String },
    ClearImage,
    Undo,
    Redo,
    ToggleNvimSync,
}

fn default_true() -> bool {
    true
}

fn parse_role(s: &str) -> Result<TokenRole> {
    match s.trim().to_ascii_lowercase().as_str() {
        "bg" | "canvas" => Ok(TokenRole::Bg),
        "fg" | "ink" => Ok(TokenRole::Fg),
        "comment" => Ok(TokenRole::Comment),
        "keyword" => Ok(TokenRole::Keyword),
        "function" | "func" => Ok(TokenRole::Function),
        "string" => Ok(TokenRole::String),
        "type" => Ok(TokenRole::Type),
        "constant" => Ok(TokenRole::Constant),
        "accent" => Ok(TokenRole::Accent),
        "special" => Ok(TokenRole::Special),
        other => anyhow::bail!("unknown pigment role '{other}'"),
    }
}

fn apply_action(app: &mut AppState, action: ApiAction) -> Result<()> {
    match action {
        ApiAction::SetHarmony { strategy } => {
            let s = HarmonyStrategy::from_name(&strategy)
                .ok_or_else(|| anyhow::anyhow!("unknown harmony '{strategy}'"))?;
            app.set_strategy(s);
        }
        ApiAction::TogglePolarity => app.toggle_polarity(),
        ApiAction::ToggleLock { role } => app.toggle_lock_role(parse_role(&role)?),
        ApiAction::UnlockAll => app.unlock_all(),
        ApiAction::SetTokenOklch {
            role,
            l,
            c,
            h,
            commit,
        } => {
            app.set_token_oklch_exact(parse_role(&role)?, l, c, h, commit);
        }
        ApiAction::SetTokenHex { role, hex } => {
            let rgb =
                Rgb::from_hex(&hex).ok_or_else(|| anyhow::anyhow!("invalid hex color '{hex}'"))?;
            app.set_token_hex_exact(parse_role(&role)?, rgb);
        }
        ApiAction::AutoContrast { role } => app.auto_fix_role_contrast(parse_role(&role)?),
        ApiAction::SetDials {
            chroma,
            contrast,
            warmth,
            commit,
        } => {
            app.set_dials_exact(chroma, contrast, warmth, commit);
        }
        ApiAction::SetSeed { seed } => {
            let cleaned = seed
                .trim()
                .trim_start_matches('#')
                .trim_start_matches("0x")
                .trim_start_matches("0X");
            let val = u64::from_str_radix(cleaned, 16)
                .or_else(|_| seed.trim().parse::<u64>())
                .with_context(|| format!("invalid seed '{seed}'"))?;
            app.set_seed(val);
        }
        ApiAction::SetName { name } => app.set_custom_name(&name),
        ApiAction::ClearImage => app.clear_image_mood(),
        ApiAction::Undo => app.undo(),
        ApiAction::Redo => app.redo(),
        ApiAction::ToggleNvimSync => app.toggle_nvim_live_sync(),
    }
    Ok(())
}

#[derive(Serialize)]
struct TokenDto {
    id: &'static str,
    label: &'static str,
    description: &'static str,
    chromatic: bool,
    locked: bool,
    hex: String,
    l: f64,
    c: f64,
    h: f64,
    max_c: f64,
    apca_lc: f64,
    wcag: f64,
    target_lc: f64,
}

#[derive(Serialize)]
struct DerivedDto {
    bg: String,
    bg_dim: String,
    bg_float: String,
    bg_highlight: String,
    bg_selection: String,
    bg_search: String,
    border: String,
    fg: String,
    fg_muted: String,
    fg_subtle: String,
    comment: String,
    keyword: String,
    func: String,
    string: String,
    #[serde(rename = "type")]
    type_name: String,
    constant: String,
    accent: String,
    special: String,
    on_accent: String,
    error: String,
    warn: String,
    info: String,
    hint: String,
    error_bg: String,
    warn_bg: String,
    info_bg: String,
    hint_bg: String,
    diff_add: String,
    diff_change: String,
    diff_delete: String,
    diff_add_bg: String,
    diff_change_bg: String,
    diff_delete_bg: String,
    diff_text_bg: String,
    terminal: Vec<String>,
}

#[derive(Serialize)]
struct ImageMoodDto {
    display_name: String,
    swatches: Vec<String>,
}

#[derive(Serialize)]
struct StudioStateDto {
    seed_hex: String,
    name: String,
    polarity: &'static str,
    strategy: &'static str,
    chroma: f64,
    contrast: f64,
    warmth: f64,
    min_apca: f64,
    min_distinctness: f64,
    can_undo: bool,
    can_redo: bool,
    tokens: Vec<TokenDto>,
    derived: DerivedDto,
    image_mood: Option<ImageMoodDto>,
    lua: String,
    default_export_path: String,
    export_exists: bool,
    live_sync: bool,
    nvim_available: bool,
}

#[derive(Serialize)]
struct VariationDto {
    seed_hex: String,
    name: String,
    strategy: &'static str,
    min_apca: f64,
    min_distinctness: f64,
    derived: DerivedDto,
    swatches: Vec<String>,
}

fn serialize_derived(p: &DerivedPalette) -> DerivedDto {
    DerivedDto {
        bg: p.bg.to_hex(),
        bg_dim: p.bg_dim.to_hex(),
        bg_float: p.bg_float.to_hex(),
        bg_highlight: p.bg_highlight.to_hex(),
        bg_selection: p.bg_selection.to_hex(),
        bg_search: p.bg_search.to_hex(),
        border: p.border.to_hex(),
        fg: p.fg.to_hex(),
        fg_muted: p.fg_muted.to_hex(),
        fg_subtle: p.fg_subtle.to_hex(),
        comment: p.comment.to_hex(),
        keyword: p.keyword.to_hex(),
        func: p.func.to_hex(),
        string: p.string.to_hex(),
        type_name: p.type_name.to_hex(),
        constant: p.constant.to_hex(),
        accent: p.accent.to_hex(),
        special: p.special.to_hex(),
        on_accent: p.on_accent.to_hex(),
        error: p.error.to_hex(),
        warn: p.warn.to_hex(),
        info: p.info.to_hex(),
        hint: p.hint.to_hex(),
        error_bg: p.error_bg.to_hex(),
        warn_bg: p.warn_bg.to_hex(),
        info_bg: p.info_bg.to_hex(),
        hint_bg: p.hint_bg.to_hex(),
        diff_add: p.diff_add.to_hex(),
        diff_change: p.diff_change.to_hex(),
        diff_delete: p.diff_delete.to_hex(),
        diff_add_bg: p.diff_add_bg.to_hex(),
        diff_change_bg: p.diff_change_bg.to_hex(),
        diff_delete_bg: p.diff_delete_bg.to_hex(),
        diff_text_bg: p.diff_text_bg.to_hex(),
        terminal: p.terminal.iter().map(|c| c.to_hex()).collect(),
    }
}

fn serialize_state(app: &AppState) -> StudioStateDto {
    let canvas_rgb = app.palette.rgb(TokenRole::Bg);
    let tokens = TokenRole::ALL
        .iter()
        .map(|&role| {
            let lch = app.palette.oklch(role);
            let rgb = app.palette.rgb(role);
            let max_c = Oklch::max_chroma(lch.l, lch.h);
            let lc = if role == TokenRole::Bg {
                0.0
            } else {
                apca_lc(rgb, canvas_rgb).abs()
            };
            let ratio = if role == TokenRole::Bg {
                1.0
            } else {
                wcag_contrast(rgb, canvas_rgb)
            };
            TokenDto {
                id: role.label(),
                label: role.label(),
                description: role.description(),
                chromatic: role.is_chromatic(),
                locked: app.locks.is_locked(role),
                hex: rgb.to_hex(),
                l: lch.l,
                c: lch.c,
                h: lch.h,
                max_c,
                apca_lc: lc,
                wcag: ratio,
                target_lc: role.target_apca_lc(app.cfg.contrast),
            }
        })
        .collect();

    let meta = app.export_metadata();
    let lua = render_lua(&app.theme, &meta);
    let exp_path = default_export_path(&app.name);
    let nvim_available = app.nvim_socket.is_some() || !discover_nvim_sockets().is_empty();

    StudioStateDto {
        seed_hex: format!("{:08x}", app.seed),
        name: app.name.clone(),
        polarity: app.cfg.polarity.label(),
        strategy: app.cfg.strategy.label(),
        chroma: app.cfg.chroma,
        contrast: app.cfg.contrast,
        warmth: app.cfg.warmth,
        min_apca: app.score.min_apca,
        min_distinctness: app.score.min_distinctness,
        can_undo: app.can_undo(),
        can_redo: app.can_redo(),
        tokens,
        derived: serialize_derived(&app.theme.derived),
        image_mood: app.image_mood.as_ref().map(|m| ImageMoodDto {
            display_name: m.display_name.clone(),
            swatches: m.source_swatches.iter().map(|c| c.to_hex()).collect(),
        }),
        lua,
        default_export_path: exp_path.display().to_string(),
        export_exists: exp_path.exists(),
        live_sync: app.live_sync,
        nvim_available,
    }
}

fn serialize_variation(card: &VariationCard) -> VariationDto {
    let swatches = [
        TokenRole::Fg,
        TokenRole::Comment,
        TokenRole::Keyword,
        TokenRole::Function,
        TokenRole::String,
        TokenRole::Type,
        TokenRole::Constant,
        TokenRole::Accent,
        TokenRole::Special,
    ]
    .iter()
    .map(|&r| card.palette.rgb(r).to_hex())
    .collect();

    VariationDto {
        seed_hex: format!("{:08x}", card.seed),
        name: card.name.clone(),
        strategy: card.strategy.label(),
        min_apca: card.score.min_apca,
        min_distinctness: card.score.min_distinctness,
        derived: serialize_derived(&card.theme.derived),
        swatches,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nvim_routes_need_a_loopback_host_and_the_token() {
        let on = NvimAccess {
            token: Some("secret".into()),
        };
        let ok = Some("127.0.0.1:4173");
        assert!(nvim_request_allowed(&on, ok, Some("secret")));
        assert!(nvim_request_allowed(&on, Some("localhost:4173"), Some("secret")));
        assert!(nvim_request_allowed(&on, Some("[::1]:4173"), Some("secret")));
        assert!(!nvim_request_allowed(&on, ok, Some("wrong")));
        assert!(!nvim_request_allowed(&on, ok, None));
        assert!(!nvim_request_allowed(&on, Some("evil.example:4173"), Some("secret")));
        assert!(!nvim_request_allowed(&on, None, Some("secret")));

        let off = NvimAccess { token: None };
        assert!(!nvim_request_allowed(&off, ok, None));
    }

    #[test]
    fn api_state_serialization_and_actions_work() {
        let mut app = AppState::new(Some(0x4F9A_2C01), None, None, None, None).unwrap();
        let dto = serialize_state(&app);
        assert_eq!(dto.seed_hex, "4f9a2c01");
        assert_eq!(dto.tokens.len(), 10);
        assert!(dto.lua.contains("vim.api.nvim_set_hl"));

        apply_action(
            &mut app,
            ApiAction::ToggleLock {
                role: "keyword".into(),
            },
        )
        .unwrap();
        assert!(app.locks.is_locked(TokenRole::Keyword));

        apply_action(&mut app, ApiAction::TogglePolarity).unwrap();
        assert_eq!(app.cfg.polarity.label(), "light");

        apply_action(&mut app, ApiAction::Undo).unwrap();
        assert_eq!(app.cfg.polarity.label(), "dark");
    }
}
