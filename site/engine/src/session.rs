//! One visitor's theme, with its history.

use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use crate::color::contrast::solve_lightness_for_apca;
use crate::color::harmony::{
    GeneratorConfig, HarmonyStrategy, LockMask, flip_polarity, generate_palette, retune_palette,
};
use crate::color::image_extract::{ImageMood, analyze_image_bytes, synthesize_from_mood};
use crate::color::naming::{name_palette, sanitize_scheme_name};
use crate::color::rng::Rng;
use crate::color::{Oklch, Rgb, apca_lc, wcag_contrast};
use crate::export::lua::{ExportMetadata, render_lua};
use crate::theme::{DesignPalette, Polarity, ResolvedTheme, TokenRole};

const HISTORY_LIMIT: usize = 80;
const MAX_NAME: usize = 48;

#[derive(Clone)]
struct Theme {
    seed: u64,
    name: String,
    custom_name: bool,
    cfg: GeneratorConfig,
    locks: LockMask,
    palette: DesignPalette,
}

pub struct Session {
    now: Theme,
    history: Vec<Theme>,
    at: usize,
    mood: Option<ImageMood>,
    cards: Vec<Theme>,
    rng: Rng,
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum Request {
    State,
    Roll,
    Palettes,
    UsePalette { index: usize },
    Harmony { strategy: String },
    Mode,
    ToggleLock { role: String },
    UnlockAll,
    Dials { chroma: f64, contrast: f64, warmth: f64, commit: bool },
    Color { role: String, l: f64, c: f64, h: f64, commit: bool },
    Hex { role: String, hex: String },
    MakeReadable { role: String },
    Rename { name: String },
    ForgetImage,
    Undo,
    Redo,
    /// A theme from a share link.
    Open(Shared),
}

#[derive(Deserialize, Serialize)]
struct Shared {
    name: String,
    mode: String,
    harmony: String,
    chroma: f64,
    contrast: f64,
    warmth: f64,
    colors: Vec<String>,
}

fn role(id: &str) -> Result<TokenRole> {
    TokenRole::ALL
        .into_iter()
        .find(|r| r.label() == id)
        .with_context(|| format!("unknown color '{id}'"))
}

fn harmony(id: &str) -> Result<HarmonyStrategy> {
    HarmonyStrategy::from_name(id).with_context(|| format!("unknown harmony '{id}'"))
}

/// Keeps a value inside `low..=high`, and rejects NaN.
fn within(value: f64, low: f64, high: f64) -> Result<f64> {
    ensure!(value.is_finite(), "invalid number");
    Ok(value.clamp(low, high))
}

impl Session {
    pub fn new(seed: u64) -> Self {
        let mut rng = Rng::new(seed);
        let seed = rng.next_u64() & 0xFFFF_FFFF;
        let cfg = GeneratorConfig::default();
        let locks = LockMask::default();
        let (palette, _) = generate_palette(seed, &cfg, None, &locks);
        let now = Theme {
            seed,
            name: name_palette(&palette, seed),
            custom_name: false,
            cfg,
            locks,
            palette,
        };
        Self {
            history: vec![now.clone()],
            now,
            at: 0,
            mood: None,
            cards: Vec::new(),
            rng,
        }
    }

    pub fn handle(&mut self, request: &[u8]) -> Result<String> {
        match serde_json::from_slice(request).context("invalid request")? {
            Request::State => {}
            Request::Roll => {
                let (seed, cfg) = (self.next_seed(), self.now.cfg);
                self.generate(seed, cfg);
            }
            Request::Palettes => return Ok(self.palettes().to_string()),
            Request::UsePalette { index } => {
                let card = self.cards.get(index).context("unknown palette")?.clone();
                let locks = self.now.locks;
                self.now = Theme { locks, ..card };
                self.record();
            }
            Request::Harmony { strategy } => {
                let cfg = GeneratorConfig { strategy: harmony(&strategy)?, ..self.now.cfg };
                self.generate(self.now.seed, cfg);
            }
            Request::Mode => {
                self.now.cfg.polarity = self.now.cfg.polarity.toggled();
                self.now.palette = flip_polarity(&self.now.palette, &self.now.cfg, &self.now.locks);
                self.record();
            }
            Request::ToggleLock { role: id } => self.now.locks.toggle(role(&id)?),
            Request::UnlockAll => self.now.locks.clear(),
            Request::Dials { chroma, contrast, warmth, commit } => {
                let old = self.now.cfg;
                let cfg = &mut self.now.cfg;
                cfg.chroma = within(chroma, 0.05, 1.0)?;
                cfg.contrast = within(contrast, 0.05, 1.0)?;
                cfg.warmth = within(warmth, -1.0, 1.0)?;
                self.now.palette = retune_palette(
                    &self.now.palette,
                    &self.now.cfg,
                    &self.now.locks,
                    self.now.cfg.chroma - old.chroma,
                    self.now.cfg.warmth - old.warmth,
                );
                self.record_if(commit);
            }
            Request::Color { role: id, l, c, h, commit } => {
                let l = within(l, 0.05, 0.99)?;
                let h = within(h, 0.0, 360.0)?.rem_euclid(360.0);
                let c = within(c, 0.0, Oklch::max_chroma(l, h).max(0.0))?;
                self.now.palette.set_oklch(role(&id)?, Oklch::new(l, c, h));
                self.record_if(commit);
            }
            Request::Hex { role: id, hex } => {
                let rgb = Rgb::from_hex(&hex)
                    .with_context(|| format!("'{hex}' is not a hex color like #7fb4ca"))?;
                self.now.palette.set_oklch(role(&id)?, rgb.to_oklch());
                self.record();
            }
            Request::MakeReadable { role: id } => {
                let role = role(&id)?;
                if role != TokenRole::Bg {
                    let palette = &mut self.now.palette;
                    let solved = solve_lightness_for_apca(
                        palette.oklch(role),
                        palette.rgb(TokenRole::Bg),
                        role.target_apca_lc(self.now.cfg.contrast),
                        palette.polarity == Polarity::Dark,
                    );
                    palette.set_oklch(role, solved);
                    self.record();
                }
            }
            Request::Rename { name } => {
                self.rename(&name);
                self.record();
            }
            Request::ForgetImage => self.mood = None,
            Request::Undo => self.travel(self.at.saturating_sub(1)),
            Request::Redo => self.travel(self.at + 1),
            Request::Open(shared) => self.open(shared)?,
        }
        Ok(self.state().to_string())
    }

    pub fn use_image(&mut self, png: &[u8]) -> Result<String> {
        let mood = analyze_image_bytes("image".into(), png)?;
        let cfg = GeneratorConfig {
            polarity: mood.suggested_polarity,
            chroma: mood.mood_chroma,
            ..self.now.cfg
        };
        self.mood = Some(mood);
        let seed = self.next_seed();
        self.generate(seed, cfg);
        Ok(self.state().to_string())
    }

    fn next_seed(&mut self) -> u64 {
        self.rng.next_u64() & 0xFFFF_FFFF
    }

    fn make(&self, seed: u64, cfg: &GeneratorConfig) -> DesignPalette {
        let (now, locks) = (Some(&self.now.palette), &self.now.locks);
        match &self.mood {
            Some(mood) => synthesize_from_mood(mood, seed, cfg, now, locks).0,
            None => generate_palette(seed, cfg, now, locks).0,
        }
    }

    fn generate(&mut self, seed: u64, cfg: GeneratorConfig) {
        self.now.palette = self.make(seed, &cfg);
        self.now.seed = seed;
        self.now.cfg = cfg;
        self.now.custom_name = false;
        self.record();
    }

    fn rename(&mut self, name: &str) {
        let short: String = name.chars().take(MAX_NAME).collect();
        self.now.name = sanitize_scheme_name(&short);
        self.now.custom_name = true;
    }

    fn record_if(&mut self, commit: bool) {
        if commit {
            self.record();
        } else {
            self.refresh_name();
        }
    }

    fn refresh_name(&mut self) {
        if !self.now.custom_name {
            self.now.name = name_palette(&self.now.palette, self.now.seed);
        }
    }

    fn record(&mut self) {
        self.refresh_name();
        self.history.truncate(self.at + 1);
        self.history.push(self.now.clone());
        if self.history.len() > HISTORY_LIMIT {
            self.history.remove(0);
        }
        self.at = self.history.len() - 1;
    }

    fn travel(&mut self, to: usize) {
        if let Some(theme) = self.history.get(to) {
            self.now = theme.clone();
            self.at = to;
        }
    }

    fn open(&mut self, shared: Shared) -> Result<()> {
        let polarity = match shared.mode.as_str() {
            "dark" => Polarity::Dark,
            "light" => Polarity::Light,
            _ => anyhow::bail!("unknown mode"),
        };
        let colors: Vec<Oklch> = shared
            .colors
            .iter()
            .filter_map(|hex| Rgb::from_hex(hex))
            .map(|rgb| rgb.to_oklch())
            .collect();
        let tokens = <[Oklch; 10]>::try_from(colors)
            .map_err(|_| anyhow::anyhow!("a theme needs ten colors"))?;
        self.now.cfg = GeneratorConfig {
            strategy: harmony(&shared.harmony)?,
            polarity,
            chroma: within(shared.chroma, 0.05, 1.0)?,
            contrast: within(shared.contrast, 0.05, 1.0)?,
            warmth: within(shared.warmth, -1.0, 1.0)?,
        };
        self.now.palette = DesignPalette::new(polarity, tokens);
        self.now.locks = LockMask::default();
        self.rename(&shared.name);
        self.history = vec![self.now.clone()];
        self.at = 0;
        self.mood = None;
        Ok(())
    }

    /// The current theme, then three new ones.
    fn palettes(&mut self) -> Value {
        let strategy = self.now.cfg.strategy;
        let mut cards = vec![self.now.clone()];
        for strategy in [strategy.next(), strategy.next().next(), strategy.prev()] {
            let seed = self.next_seed();
            let cfg = GeneratorConfig { strategy, ..self.now.cfg };
            let palette = self.make(seed, &cfg);
            cards.push(Theme {
                seed,
                name: name_palette(&palette, seed),
                custom_name: false,
                cfg,
                locks: self.now.locks,
                palette,
            });
        }
        self.cards = cards;
        self.cards
            .iter()
            .map(|card| {
                json!({
                    "name": card.name,
                    "strategy": card.cfg.strategy.label(),
                    "colors": hex_colors(&card.palette),
                })
            })
            .collect()
    }

    fn state(&self) -> Value {
        let Theme { palette, cfg, locks, name, .. } = &self.now;
        let theme = ResolvedTheme::compile(palette);
        let canvas = palette.rgb(TokenRole::Bg);
        let tokens: Vec<Value> = TokenRole::ALL
            .into_iter()
            .map(|role| {
                let lch = palette.oklch(role);
                let rgb = palette.rgb(role);
                let is_canvas = role == TokenRole::Bg;
                json!({
                    "id": role.label(),
                    "hex": rgb.to_hex(),
                    "chromatic": role.is_chromatic(),
                    "locked": locks.is_locked(role),
                    "l": lch.l,
                    "c": lch.c,
                    "h": lch.h,
                    "max_c": Oklch::max_chroma(lch.l, lch.h),
                    "contrast": if is_canvas { 0.0 } else { apca_lc(rgb, canvas).abs() },
                    "target": role.target_apca_lc(cfg.contrast),
                })
            })
            .collect();

        let groups: Map<String, Value> = theme
            .entries
            .iter()
            .map(|entry| {
                let s = &entry.spec;
                let hex = |c: Option<Rgb>| c.map(|c| c.to_hex());
                let group = json!({
                    "fg": hex(s.fg), "bg": hex(s.bg), "sp": hex(s.sp),
                    "bold": s.bold, "italic": s.italic, "underline": s.underline,
                    "undercurl": s.undercurl, "strikethrough": s.strikethrough, "link": s.link,
                });
                (entry.name.to_string(), group)
            })
            .collect();

        let d = &theme.derived;
        let meta = ExportMetadata {
            name: name.clone(),
            seed: self.now.seed,
            strategy: cfg.strategy,
            image_source: None,
        };
        let readable = |color| readable_on(color, d.fg, &[d.bg, d.bg_float, d.bg_highlight]);
        json!({
            "name": name,
            "mode": cfg.polarity.label(),
            "strategy": cfg.strategy.label(),
            "chroma": cfg.chroma,
            "contrast": cfg.contrast,
            "warmth": cfg.warmth,
            "tokens": tokens,
            "groups": groups,
            "terminal": d.terminal.iter().map(|c| c.to_hex()).collect::<Vec<_>>(),
            "ui": {
                "bg": d.bg.to_hex(), "bg-dim": d.bg_dim.to_hex(), "bg-float": d.bg_float.to_hex(),
                "bg-highlight": d.bg_highlight.to_hex(), "bg-selection": d.bg_selection.to_hex(),
                "border": d.border.to_hex(), "fg": d.fg.to_hex(), "fg-muted": readable(d.fg_muted),
                "accent": d.accent.to_hex(), "on-accent": d.on_accent.to_hex(), "warn": readable(d.warn),
            },
            "can_undo": self.at > 0,
            "can_redo": self.at + 1 < self.history.len(),
            "has_image": self.mood.is_some(),
            "image_colors": self.mood.iter().flat_map(|m| &m.chromatic_anchors)
                .map(|c| c.to_rgb().to_hex()).collect::<Vec<_>>(),
            "lua": render_lua(&theme, &meta),
        })
    }
}

/// Moves a small-text color of the page toward the main text color until it reaches the WCAG AA
/// contrast of 4.5 on every surface. The exported theme keeps its own softer values.
fn readable_on(color: Rgb, text: Rgb, surfaces: &[Rgb]) -> String {
    (0..=20)
        .map(|step| color.mix_oklab(text, step as f64 / 20.0))
        .find(|c| surfaces.iter().all(|s| wcag_contrast(*c, *s) >= 4.5))
        .unwrap_or(text)
        .to_hex()
}

fn hex_colors(palette: &DesignPalette) -> Vec<String> {
    TokenRole::ALL.into_iter().map(|r| palette.rgb(r).to_hex()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn call(session: &mut Session, request: Value) -> Value {
        serde_json::from_str(&session.handle(request.to_string().as_bytes()).unwrap()).unwrap()
    }

    #[test]
    fn roll_keeps_locked_colors_and_can_be_undone() {
        let mut s = Session::new(7);
        let before = call(&mut s, json!({"type": "toggle_lock", "role": "keyword"}));
        let after = call(&mut s, json!({"type": "roll"}));
        assert_eq!(before["tokens"][3]["hex"], after["tokens"][3]["hex"]);
        assert_ne!(before["lua"], after["lua"]);
        let undone = call(&mut s, json!({"type": "undo"}));
        assert_eq!(before["tokens"][5]["hex"], undone["tokens"][5]["hex"]);
    }

    #[test]
    fn a_shared_theme_opens_with_the_same_colors() {
        let mut author = Session::new(1);
        let theme = call(&mut author, json!({"type": "rename", "name": "Ember Slate"}));
        let colors: Vec<_> = theme["tokens"].as_array().unwrap().iter().map(|t| t["hex"].clone()).collect();
        let link = json!({
            "type": "open", "name": theme["name"], "mode": theme["mode"], "harmony": theme["strategy"],
            "chroma": theme["chroma"], "contrast": theme["contrast"], "warmth": theme["warmth"], "colors": colors,
        });
        let opened = call(&mut Session::new(2), link);
        assert_eq!(opened["name"], "ember-slate");
        for i in 0..10 {
            assert_eq!(opened["tokens"][i]["hex"], theme["tokens"][i]["hex"]);
        }
    }

    #[test]
    fn broken_links_are_refused() {
        let mut s = Session::new(1);
        for (mode, colors) in [("dark", vec!["#000000"]), ("purple", vec!["#000000"; 10]), ("dark", vec!["nope"; 10])] {
            let request = json!({
                "type": "open", "name": "x\"); os.execute(\"", "mode": mode, "harmony": "triadic",
                "chroma": 0.5, "contrast": 0.5, "warmth": 0.0, "colors": colors,
            });
            assert!(s.handle(request.to_string().as_bytes()).is_err());
        }
    }

    #[test]
    fn a_shared_name_cannot_inject_code() {
        let mut s = Session::new(1);
        let state = call(&mut s, json!({"type": "rename", "name": "x\")\nos.execute(\"rm\")--"}));
        let name = state["name"].as_str().unwrap();
        assert!(name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_'), "{name}");
    }

    #[test]
    fn small_text_of_the_page_is_readable_in_both_modes() {
        let rgb = |v: &Value| Rgb::from_hex(v.as_str().unwrap()).unwrap();
        let mut s = Session::new(7);
        for round in 0..60 {
            call(&mut s, json!({ "type": if round % 10 == 0 { "mode" } else { "roll" } }));
            let ui = &s.state()["ui"];
            for text in ["fg-muted", "warn"] {
                for surface in ["bg", "bg-float", "bg-highlight"] {
                    let got = wcag_contrast(rgb(&ui[text]), rgb(&ui[surface]));
                    assert!(got >= 4.5, "{text} on {surface}: {got}");
                }
            }
        }
    }
}
