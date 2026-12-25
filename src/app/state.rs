//! Core application state, undo/redo history, direct pigment manipulation,
//! variation generation, image discovery, and safe export workflow.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use anyhow::Result;

use crate::color::contrast::solve_lightness_for_apca;
use crate::color::harmony::{
    flip_polarity, generate_palette, retune_palette, score_palette, AestheticScore,
    GeneratorConfig, HarmonyStrategy, LockMask,
};
use crate::color::image_extract::{analyze_image, synthesize_from_mood, ImageMood};
use crate::color::naming::{name_palette, sanitize_scheme_name};
use crate::color::rng::random_seed;
use crate::color::{Oklch, Rgb};
use crate::export::lua::{default_export_path, next_available_path, write_lua_file, ExportMetadata};
use crate::export::nvim_rpc::{discover_nvim_sockets, push_live_preview};
use crate::theme::{DesignPalette, Polarity, ResolvedTheme, TokenRole};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PreviewTab {
    Rust,
    Lua,
    TypeScript,
    DiffAndUi,
}

impl PreviewTab {
    pub const ALL: [PreviewTab; 4] = [
        PreviewTab::Rust,
        PreviewTab::Lua,
        PreviewTab::TypeScript,
        PreviewTab::DiffAndUi,
    ];

    pub const fn title(self) -> &'static str {
        match self {
            PreviewTab::Rust => "1 palette.rs",
            PreviewTab::Lua => "2 studio.lua",
            PreviewTab::TypeScript => "3 canvas.tsx",
            PreviewTab::DiffAndUi => "4 inspect.diff",
        }
    }

    pub const fn filename(self) -> &'static str {
        match self {
            PreviewTab::Rust => "src/palette.rs",
            PreviewTab::Lua => "lua/tempera/studio.lua",
            PreviewTab::TypeScript => "ui/canvas.tsx",
            PreviewTab::DiffAndUi => "git/inspect.diff",
        }
    }

    pub const fn filetype(self) -> &'static str {
        match self {
            PreviewTab::Rust => "rust",
            PreviewTab::Lua => "lua",
            PreviewTab::TypeScript => "typescriptreact",
            PreviewTab::DiffAndUi => "diff",
        }
    }

    pub const fn next(self) -> Self {
        match self {
            PreviewTab::Rust => PreviewTab::Lua,
            PreviewTab::Lua => PreviewTab::TypeScript,
            PreviewTab::TypeScript => PreviewTab::DiffAndUi,
            PreviewTab::DiffAndUi => PreviewTab::Rust,
        }
    }
}

#[derive(Debug, Clone)]
pub struct Snapshot {
    pub seed: u64,
    pub name: String,
    pub custom_name: bool,
    pub cfg: GeneratorConfig,
    pub locks: LockMask,
    pub palette: DesignPalette,
}

#[derive(Debug, Clone)]
pub struct VariationCard {
    pub seed: u64,
    pub name: String,
    pub strategy: HarmonyStrategy,
    pub palette: DesignPalette,
    pub theme: ResolvedTheme,
    pub score: AestheticScore,
}

#[derive(Debug, Clone)]
pub struct ImagePickerState {
    pub input: String,
    pub candidates: Vec<PathBuf>,
    pub selected: usize,
    pub error: Option<String>,
}

#[derive(Debug, Clone)]
pub struct ExportDialogState {
    pub name_input: String,
    pub target_path: PathBuf,
    pub exists: bool,
    pub confirm_overwrite: bool,
    pub error: Option<String>,
}

#[derive(Debug, Clone)]
pub struct InputPromptState {
    pub input: String,
    pub error: Option<String>,
}

#[derive(Debug, Clone)]
pub enum Overlay {
    None,
    Help,
    Variations(Vec<VariationCard>),
    ImagePicker(ImagePickerState),
    Export(ExportDialogState),
    SeedOrHex(InputPromptState),
}

pub struct AppState {
    pub seed: u64,
    pub name: String,
    pub custom_name: bool,
    pub cfg: GeneratorConfig,
    pub locks: LockMask,
    pub palette: DesignPalette,
    pub theme: ResolvedTheme,
    pub score: AestheticScore,
    pub selected_role: TokenRole,
    pub preview_tab: PreviewTab,
    pub show_float_preview: bool,
    pub image_mood: Option<ImageMood>,

    history: Vec<Snapshot>,
    history_idx: usize,

    pub overlay: Overlay,
    pub nvim_socket: Option<PathBuf>,
    pub live_sync: bool,
    toast: Option<(String, Instant)>,
    pub should_quit: bool,
}

impl AppState {
    pub fn new(
        initial_seed: Option<u64>,
        initial_strategy: Option<HarmonyStrategy>,
        initial_polarity: Option<Polarity>,
        initial_image: Option<&Path>,
        nvim_socket: Option<PathBuf>,
    ) -> Result<Self> {
        let seed = initial_seed.unwrap_or_else(random_seed);
        let mut cfg = GeneratorConfig::default();
        if let Some(s) = initial_strategy {
            cfg.strategy = s;
        }
        if let Some(p) = initial_polarity {
            cfg.polarity = p;
        }

        let locks = LockMask::default();
        let mut image_mood = None;

        let (palette, score) = if let Some(img_path) = initial_image {
            let mood = analyze_image(img_path)?;
            if initial_polarity.is_none() {
                cfg.polarity = mood.suggested_polarity;
            }
            cfg.chroma = mood.mood_chroma;
            let res = synthesize_from_mood(&mood, seed, &cfg, None, &locks);
            image_mood = Some(mood);
            res
        } else {
            generate_palette(seed, &cfg, None, &locks)
        };

        let name = name_palette(&palette, seed);
        let theme = ResolvedTheme::compile(&palette);

        let initial_snap = Snapshot {
            seed,
            name: name.clone(),
            custom_name: false,
            cfg,
            locks,
            palette: palette.clone(),
        };

        let live_sync = nvim_socket.is_some();
        let mut app = Self {
            seed,
            name,
            custom_name: false,
            cfg,
            locks,
            palette,
            theme,
            score,
            selected_role: TokenRole::Keyword,
            preview_tab: PreviewTab::Rust,
            show_float_preview: false,
            image_mood,
            history: vec![initial_snap],
            history_idx: 0,
            overlay: Overlay::None,
            nvim_socket,
            live_sync,
            toast: None,
            should_quit: false,
        };

        if app.live_sync {
            app.sync_to_nvim();
        }
        Ok(app)
    }

    pub fn toast(&mut self, msg: impl Into<String>) {
        self.toast = Some((msg.into(), Instant::now()));
    }

    pub fn active_toast(&self) -> Option<&str> {
        self.toast.as_ref().and_then(|(msg, ts)| {
            if ts.elapsed() < Duration::from_secs(4) {
                Some(msg.as_str())
            } else {
                None
            }
        })
    }

    pub fn export_metadata(&self) -> ExportMetadata {
        ExportMetadata {
            name: self.name.clone(),
            seed: self.seed,
            strategy: self.cfg.strategy,
            image_source: self.image_mood.as_ref().map(|m| m.display_name.clone()),
        }
    }

    fn commit_palette(&mut self, push_history: bool) {
        self.score = score_palette(&self.palette, &self.cfg);
        self.theme = ResolvedTheme::compile(&self.palette);
        if !self.custom_name {
            self.name = name_palette(&self.palette, self.seed);
        }
        if push_history {
            self.history.truncate(self.history_idx + 1);
            self.history.push(Snapshot {
                seed: self.seed,
                name: self.name.clone(),
                custom_name: self.custom_name,
                cfg: self.cfg,
                locks: self.locks,
                palette: self.palette.clone(),
            });
            if self.history.len() > 80 {
                self.history.remove(0);
            }
            self.history_idx = self.history.len() - 1;
        }
        if self.live_sync {
            self.sync_to_nvim();
        }
    }

    fn apply_snapshot(&mut self, snap: Snapshot) {
        self.seed = snap.seed;
        self.name = snap.name;
        self.custom_name = snap.custom_name;
        self.cfg = snap.cfg;
        self.locks = snap.locks;
        self.palette = snap.palette;
        self.score = score_palette(&self.palette, &self.cfg);
        self.theme = ResolvedTheme::compile(&self.palette);
        if self.live_sync {
            self.sync_to_nvim();
        }
    }

    /// Roll a fresh theme (respecting locks and image mood if loaded).
    pub fn roll_new(&mut self) {
        self.seed = random_seed();
        self.custom_name = false;
        let (pal, _) = if let Some(ref mood) = self.image_mood {
            synthesize_from_mood(mood, self.seed, &self.cfg, Some(&self.palette), &self.locks)
        } else {
            generate_palette(self.seed, &self.cfg, Some(&self.palette), &self.locks)
        };
        self.palette = pal;
        self.commit_palette(true);
    }

    /// Regenerate from the current seed (e.g., when changing harmony strategy).
    pub fn regenerate_current_seed(&mut self) {
        self.custom_name = false;
        let (pal, _) = if let Some(ref mood) = self.image_mood {
            synthesize_from_mood(mood, self.seed, &self.cfg, Some(&self.palette), &self.locks)
        } else {
            generate_palette(self.seed, &self.cfg, Some(&self.palette), &self.locks)
        };
        self.palette = pal;
        self.commit_palette(true);
    }

    pub fn can_undo(&self) -> bool {
        self.history_idx > 0
    }

    pub fn can_redo(&self) -> bool {
        self.history_idx + 1 < self.history.len()
    }

    pub fn set_strategy(&mut self, strategy: HarmonyStrategy) {
        self.cfg.strategy = strategy;
        self.regenerate_current_seed();
    }

    pub fn set_seed(&mut self, seed: u64) {
        self.seed = seed;
        self.custom_name = false;
        self.regenerate_current_seed();
    }

    pub fn set_custom_name(&mut self, raw: &str) {
        self.name = sanitize_scheme_name(raw);
        self.custom_name = true;
    }

    pub fn toggle_lock_role(&mut self, role: TokenRole) {
        self.locks.toggle(role);
    }

    pub fn set_token_oklch_exact(&mut self, role: TokenRole, l: f64, c: f64, h: f64, push_history: bool) {
        let l = l.clamp(0.05, 0.99);
        let h = h.rem_euclid(360.0);
        let max_c = Oklch::max_chroma(l, h);
        let c = c.clamp(0.0, max_c.max(0.0));
        self.palette.set_oklch(role, Oklch::new(l, c, h));
        self.commit_palette(push_history);
    }

    pub fn set_token_hex_exact(&mut self, role: TokenRole, rgb: Rgb) {
        self.palette.set_oklch(role, rgb.to_oklch());
        self.commit_palette(true);
    }

    pub fn auto_fix_role_contrast(&mut self, role: TokenRole) {
        if role == TokenRole::Bg {
            return;
        }
        let bg = self.palette.rgb(TokenRole::Bg);
        let cur = self.palette.oklch(role);
        let target = role.target_apca_lc(self.cfg.contrast);
        let is_dark = self.palette.polarity == Polarity::Dark;
        let solved = solve_lightness_for_apca(cur, bg, target, is_dark);
        self.palette.set_oklch(role, solved);
        self.commit_palette(true);
    }

    pub fn set_dials_exact(&mut self, chroma: f64, contrast: f64, warmth: f64, push_history: bool) {
        let chroma = chroma.clamp(0.05, 1.0);
        let contrast = contrast.clamp(0.05, 1.0);
        let warmth = warmth.clamp(-1.0, 1.0);
        let dc = chroma - self.cfg.chroma;
        let dw = warmth - self.cfg.warmth;
        self.cfg.chroma = chroma;
        self.cfg.contrast = contrast;
        self.cfg.warmth = warmth;
        self.palette = retune_palette(&self.palette, &self.cfg, &self.locks, dc, dw);
        self.commit_palette(push_history);
    }

    pub fn apply_image_mood(&mut self, mood: ImageMood) {
        self.cfg.polarity = mood.suggested_polarity;
        self.cfg.chroma = mood.mood_chroma;
        self.seed = random_seed();
        self.custom_name = false;
        let (pal, _) = synthesize_from_mood(&mood, self.seed, &self.cfg, Some(&self.palette), &self.locks);
        self.image_mood = Some(mood);
        self.palette = pal;
        self.commit_palette(true);
    }

    pub fn generate_variation_cards(&self) -> Vec<VariationCard> {
        let mut cards = Vec::with_capacity(4);
        let strategies = [
            self.cfg.strategy,
            self.cfg.strategy.next(),
            self.cfg.strategy.next().next(),
            self.cfg.strategy.prev(),
        ];
        for (idx, strat) in strategies.into_iter().enumerate() {
            let vseed = random_seed() ^ ((idx as u64 + 1) * 0x517C_C1B7);
            let mut vcfg = self.cfg;
            vcfg.strategy = strat;
            let (pal, sc) = if let Some(ref mood) = self.image_mood {
                synthesize_from_mood(mood, vseed, &vcfg, Some(&self.palette), &self.locks)
            } else {
                generate_palette(vseed, &vcfg, Some(&self.palette), &self.locks)
            };
            let vname = name_palette(&pal, vseed);
            let vtheme = ResolvedTheme::compile(&pal);
            cards.push(VariationCard {
                seed: vseed,
                name: vname,
                strategy: strat,
                palette: pal,
                theme: vtheme,
                score: sc,
            });
        }
        cards
    }

    /// The current theme as a card, so it can be shown and picked next to its variations.
    pub fn current_as_card(&self) -> VariationCard {
        VariationCard {
            seed: self.seed,
            name: self.name.clone(),
            strategy: self.cfg.strategy,
            palette: self.palette.clone(),
            theme: self.theme.clone(),
            score: self.score.clone(),
        }
    }

    pub fn adopt_variation_card(&mut self, card: VariationCard) {
        self.seed = card.seed;
        self.cfg.strategy = card.strategy;
        self.palette = card.palette;
        self.custom_name = false;
        self.commit_palette(true);
    }

    pub fn next_harmony(&mut self) {
        self.cfg.strategy = self.cfg.strategy.next();
        self.regenerate_current_seed();
        self.toast(format!("Harmony → {}", self.cfg.strategy.label()));
    }

    pub fn prev_harmony(&mut self) {
        self.cfg.strategy = self.cfg.strategy.prev();
        self.regenerate_current_seed();
        self.toast(format!("Harmony → {}", self.cfg.strategy.label()));
    }

    pub fn toggle_polarity(&mut self) {
        self.cfg.polarity = self.cfg.polarity.toggled();
        self.custom_name = false;
        self.palette = flip_polarity(&self.palette, &self.cfg, &self.locks);
        self.commit_palette(true);
        self.toast(format!("Mode → {}", self.cfg.polarity.label()));
    }

    pub fn nudge_global_chroma(&mut self, delta: f64) {
        self.cfg.chroma = (self.cfg.chroma + delta).clamp(0.05, 1.0);
        self.palette = retune_palette(&self.palette, &self.cfg, &self.locks, delta, 0.0);
        self.commit_palette(true);
    }

    pub fn nudge_global_contrast(&mut self, delta: f64) {
        self.cfg.contrast = (self.cfg.contrast + delta).clamp(0.05, 1.0);
        self.palette = retune_palette(&self.palette, &self.cfg, &self.locks, 0.0, 0.0);
        self.commit_palette(true);
    }

    pub fn nudge_global_warmth(&mut self, delta: f64) {
        self.cfg.warmth = (self.cfg.warmth + delta).clamp(-1.0, 1.0);
        self.palette = retune_palette(&self.palette, &self.cfg, &self.locks, 0.0, delta);
        self.commit_palette(true);
    }

    pub fn select_next_role(&mut self) {
        let next = (self.selected_role.index() + 1) % TokenRole::ALL.len();
        self.selected_role = TokenRole::from_index(next);
    }

    pub fn select_prev_role(&mut self) {
        let len = TokenRole::ALL.len();
        let prev = (self.selected_role.index() + len - 1) % len;
        self.selected_role = TokenRole::from_index(prev);
    }

    pub fn toggle_lock_selected(&mut self) {
        self.locks.toggle(self.selected_role);
        let state = if self.locks.is_locked(self.selected_role) {
            "locked"
        } else {
            "unlocked"
        };
        self.toast(format!("{} {state}", self.selected_role.label()));
    }

    pub fn unlock_all(&mut self) {
        self.locks.clear();
        self.toast("All pigments unlocked");
    }

    pub fn nudge_selected_oklch(&mut self, dl: f64, dc: f64, dh: f64) {
        let cur = self.palette.oklch(self.selected_role);
        let new_l = (cur.l + dl).clamp(0.05, 0.99);
        let new_h = (cur.h + dh).rem_euclid(360.0);
        let max_c = Oklch::max_chroma(new_l, new_h);
        let new_c = (cur.c + dc).clamp(0.0, max_c.max(0.0));
        self.palette
            .set_oklch(self.selected_role, Oklch::new(new_l, new_c, new_h));
        self.commit_palette(true);
    }

    /// Snap the selected pigment's lightness cleanly to its target APCA contrast.
    pub fn auto_fix_selected_contrast(&mut self) {
        if self.selected_role == TokenRole::Bg {
            self.toast("Select a foreground or syntax pigment to auto-contrast");
            return;
        }
        let bg = self.palette.rgb(TokenRole::Bg);
        let cur = self.palette.oklch(self.selected_role);
        let target = self.selected_role.target_apca_lc(self.cfg.contrast);
        let is_dark = self.palette.polarity == Polarity::Dark;
        let solved = solve_lightness_for_apca(cur, bg, target, is_dark);
        self.palette.set_oklch(self.selected_role, solved);
        self.commit_palette(true);
        self.toast(format!(
            "Auto-contrasted {} → Lc {:.0}",
            self.selected_role.label(),
            target
        ));
    }

    pub fn undo(&mut self) {
        if self.history_idx > 0 {
            self.history_idx -= 1;
            let snap = self.history[self.history_idx].clone();
            self.apply_snapshot(snap);
            self.toast(format!(
                "Undo ({}/{})",
                self.history_idx + 1,
                self.history.len()
            ));
        } else {
            self.toast("Already at oldest state");
        }
    }

    pub fn redo(&mut self) {
        if self.history_idx + 1 < self.history.len() {
            self.history_idx += 1;
            let snap = self.history[self.history_idx].clone();
            self.apply_snapshot(snap);
            self.toast(format!(
                "Redo ({}/{})",
                self.history_idx + 1,
                self.history.len()
            ));
        } else {
            self.toast("Already at latest state");
        }
    }

    pub fn open_variations(&mut self) {
        let mut cards = Vec::with_capacity(4);
        let strategies = [
            self.cfg.strategy,
            self.cfg.strategy.next(),
            self.cfg.strategy.next().next(),
            self.cfg.strategy.prev(),
        ];

        for (idx, strat) in strategies.into_iter().enumerate() {
            let vseed = random_seed() ^ ((idx as u64 + 1) * 0x517C_C1B7);
            let mut vcfg = self.cfg;
            vcfg.strategy = strat;
            let (pal, sc) = if let Some(ref mood) = self.image_mood {
                synthesize_from_mood(mood, vseed, &vcfg, Some(&self.palette), &self.locks)
            } else {
                generate_palette(vseed, &vcfg, Some(&self.palette), &self.locks)
            };
            let vname = name_palette(&pal, vseed);
            let vtheme = ResolvedTheme::compile(&pal);
            cards.push(VariationCard {
                seed: vseed,
                name: vname,
                strategy: strat,
                palette: pal,
                theme: vtheme,
                score: sc,
            });
        }
        self.overlay = Overlay::Variations(cards);
    }

    pub fn pick_variation(&mut self, idx: usize) {
        let chosen = if let Overlay::Variations(ref cards) = self.overlay {
            cards.get(idx).cloned()
        } else {
            None
        };
        if let Some(card) = chosen {
            self.seed = card.seed;
            self.cfg.strategy = card.strategy;
            self.palette = card.palette;
            self.custom_name = false;
            self.overlay = Overlay::None;
            self.commit_palette(true);
            self.toast(format!("Adopted variation '{}'", self.name));
        }
    }

    pub fn open_image_picker(&mut self) {
        let candidates = discover_local_images();
        self.overlay = Overlay::ImagePicker(ImagePickerState {
            input: String::new(),
            candidates,
            selected: 0,
            error: None,
        });
    }

    pub fn load_image_from_path(&mut self, path: &Path) {
        match analyze_image(path) {
            Ok(mood) => {
                self.cfg.polarity = mood.suggested_polarity;
                self.cfg.chroma = mood.mood_chroma;
                self.seed = random_seed();
                self.custom_name = false;
                let (pal, _) =
                    synthesize_from_mood(&mood, self.seed, &self.cfg, Some(&self.palette), &self.locks);
                let disp = mood.display_name.clone();
                self.image_mood = Some(mood);
                self.palette = pal;
                self.overlay = Overlay::None;
                self.commit_palette(true);
                self.toast(format!("Extracted mood from {disp}"));
            }
            Err(e) => {
                if let Overlay::ImagePicker(ref mut st) = self.overlay {
                    st.error = Some(e.to_string());
                } else {
                    self.toast(format!("Image error: {e}"));
                }
            }
        }
    }

    pub fn clear_image_mood(&mut self) {
        if self.image_mood.take().is_some() {
            self.toast("Returned to procedural studio mode");
        }
    }

    pub fn open_export_dialog(&mut self) {
        let path = default_export_path(&self.name);
        let exists = path.exists();
        self.overlay = Overlay::Export(ExportDialogState {
            name_input: self.name.clone(),
            target_path: path,
            exists,
            confirm_overwrite: false,
            error: None,
        });
    }

    pub fn refresh_export_dialog_path(&mut self) {
        if let Overlay::Export(ref mut st) = self.overlay {
            let slug = sanitize_scheme_name(&st.name_input);
            st.target_path = default_export_path(&slug);
            st.exists = st.target_path.exists();
            st.confirm_overwrite = false;
            st.error = None;
        }
    }

    pub fn suggest_unique_export_name(&mut self) {
        if let Overlay::Export(ref mut st) = self.overlay {
            let unique = next_available_path(&st.target_path);
            if let Some(stem) = unique.file_stem() {
                st.name_input = stem.to_string_lossy().into_owned();
                st.target_path = unique;
                st.exists = false;
                st.confirm_overwrite = false;
                st.error = None;
            }
        }
    }

    pub fn execute_export(&mut self) {
        let (slug, path, exists, confirmed) = match &self.overlay {
            Overlay::Export(st) => (
                sanitize_scheme_name(&st.name_input),
                st.target_path.clone(),
                st.exists,
                st.confirm_overwrite,
            ),
            _ => return,
        };

        if exists && !confirmed {
            if let Overlay::Export(ref mut st) = self.overlay {
                st.error = Some(
                    "File exists! Press Ctrl+f to confirm overwrite, or Tab for a unique name."
                        .into(),
                );
            }
            return;
        }

        self.name = slug.clone();
        self.custom_name = true;
        let meta = self.export_metadata();
        match write_lua_file(&path, &self.theme, &meta, confirmed) {
            Ok(()) => {
                self.overlay = Overlay::None;
                self.toast(format!(
                    "Saved {}  →  :colorscheme {slug}",
                    path.display()
                ));
            }
            Err(e) => {
                if let Overlay::Export(ref mut st) = self.overlay {
                    st.error = Some(e.to_string());
                }
            }
        }
    }

    pub fn open_seed_or_hex_prompt(&mut self) {
        self.overlay = Overlay::SeedOrHex(InputPromptState {
            input: String::new(),
            error: None,
        });
    }

    pub fn submit_seed_or_hex(&mut self) {
        let raw = match &self.overlay {
            Overlay::SeedOrHex(st) => st.input.trim().to_string(),
            _ => return,
        };
        if raw.is_empty() {
            self.overlay = Overlay::None;
            return;
        }

        // If it parses as a 6-digit hex color with leading `#`, apply directly to selected pigment!
        if raw.starts_with('#')
            && raw.len() == 7
            && let Some(rgb) = Rgb::from_hex(&raw)
        {
            self.palette.set_oklch(self.selected_role, rgb.to_oklch());
            self.overlay = Overlay::None;
            self.commit_palette(true);
            self.toast(format!("Set {} = {}", self.selected_role.label(), rgb));
            return;
        }

        // Otherwise parse as hex (0x... or #...) or decimal seed
        let cleaned = raw
            .trim_start_matches('#')
            .trim_start_matches("0x")
            .trim_start_matches("0X");
        let parsed = u64::from_str_radix(cleaned, 16).or_else(|_| raw.parse::<u64>());
        match parsed {
            Ok(new_seed) => {
                self.seed = new_seed;
                self.custom_name = false;
                self.overlay = Overlay::None;
                self.regenerate_current_seed();
                self.toast(format!("Seed → #{:08x}", self.seed));
            }
            Err(_) => {
                if let Overlay::SeedOrHex(ref mut st) = self.overlay {
                    st.error = Some(
                        "Enter a #rrggbb color for the selected swatch, or a hex/numeric seed"
                            .into(),
                    );
                }
            }
        }
    }

    /// Toggle or initialize live sync with a running Neovim instance.
    pub fn toggle_nvim_live_sync(&mut self) {
        if self.live_sync {
            self.live_sync = false;
            self.toast("Neovim live sync paused");
            return;
        }
        if self.nvim_socket.is_none() {
            let sockets = discover_nvim_sockets();
            if let Some(first) = sockets.into_iter().next() {
                self.nvim_socket = Some(first);
            } else {
                self.toast("No running Neovim socket found (start nvim --listen /tmp/nvim.sock)");
                return;
            }
        }
        self.live_sync = true;
        self.sync_to_nvim();
    }

    pub fn sync_to_nvim(&mut self) {
        let Some(ref sock) = self.nvim_socket else {
            return;
        };
        let meta = self.export_metadata();
        match push_live_preview(sock, &self.theme, &meta) {
            Ok(()) => {
                let short = sock
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_else(|| sock.display().to_string());
                self.toast(format!("Synced live → nvim ({short})"));
            }
            Err(e) => {
                self.live_sync = false;
                self.toast(format!("Neovim sync failed: {e}"));
            }
        }
    }
}

/// Scan current working directory, `~/Pictures`, and `~/Downloads` for image files.
fn discover_local_images() -> Vec<PathBuf> {
    let mut dirs_to_scan = Vec::new();
    if let Ok(cwd) = std::env::current_dir() {
        dirs_to_scan.push(cwd);
    }
    if let Some(pic) = dirs::picture_dir() {
        dirs_to_scan.push(pic);
    }
    if let Some(dl) = dirs::download_dir() {
        dirs_to_scan.push(dl);
    }

    let exts = ["png", "jpg", "jpeg", "webp", "bmp", "gif"];
    let mut found = Vec::new();

    for dir in dirs_to_scan {
        if let Ok(entries) = fs::read_dir(&dir) {
            for entry in entries.flatten() {
                let p = entry.path();
                if p.is_file()
                    && let Some(ext) = p.extension().and_then(|e| e.to_str())
                    && exts.contains(&ext.to_ascii_lowercase().as_str())
                    && !found.contains(&p)
                {
                    found.push(p);
                    if found.len() >= 24 {
                        return found;
                    }
                }
            }
        }
    }
    found
}
