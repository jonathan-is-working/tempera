mod app;
mod color;
mod export;
mod nvim_embed;
mod theme;
mod ui;
mod web;

use std::io::{self, Stdout};
use std::path::PathBuf;
use std::time::Duration;

use anyhow::{Context, Result};
use clap::{Parser, Subcommand};
use crossterm::event::{self, Event, KeyEventKind};
use crossterm::execute;
use crossterm::terminal::{
    disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen,
};
use ratatui::backend::CrosstermBackend;
use ratatui::Terminal;

use crate::app::{handle_key, AppState};
use crate::color::harmony::{generate_palette, GeneratorConfig, HarmonyStrategy, LockMask};
use crate::color::image_extract::{analyze_image, synthesize_from_mood};
use crate::color::naming::{name_palette, sanitize_scheme_name};
use crate::color::rng::random_seed;
use crate::export::lua::{default_export_path, render_lua, write_lua_file, ExportMetadata};
use crate::theme::{Polarity, ResolvedTheme};

#[derive(Parser, Debug)]
#[command(
    name = "tempera",
    version,
    about = "A keyboard-first Neovim colorscheme design studio grounded in OKLCH & APCA"
)]
struct Cli {
    /// Start from a deterministic seed (hex like 4f9a2c01 or decimal)
    #[arg(long)]
    seed: Option<String>,

    /// Extract mood from an image file (png, jpg, webp, bmp, gif)
    #[arg(short, long)]
    image: Option<PathBuf>,

    /// Initial harmony strategy (analogous, split-comp, triadic, warm-cool, mono-accent, tetradic)
    #[arg(long)]
    harmony: Option<String>,

    /// Start in light mode instead of dark mode
    #[arg(long)]
    light: bool,

    /// Start in dark mode (overrides image auto-polarity)
    #[arg(long, conflicts_with = "light")]
    dark: bool,

    /// Live-sync preview into a running Neovim server socket (e.g. --nvim /tmp/nvim.sock)
    #[arg(long)]
    nvim: Option<PathBuf>,

    #[command(subcommand)]
    command: Option<Commands>,
}

#[derive(Subcommand, Debug)]
enum Commands {
    /// Launch the interactive local web studio in your browser
    Web {
        /// Port to listen on
        #[arg(short, long, default_value_t = 4173)]
        port: u16,

        /// Host address to bind
        #[arg(long, default_value = "127.0.0.1")]
        host: String,

        /// Automatically open the studio URL in your default browser
        #[arg(long)]
        open: bool,

        /// Read static assets live from ./web on disk (for frontend development)
        #[arg(long)]
        dev: bool,
    },

    /// Generate and export a standalone Neovim Lua colorscheme non-interactively
    Export {
        /// Output file path (defaults to ~/.config/nvim/colors/<name>.lua, or '-' for stdout)
        #[arg(short, long)]
        out: Option<PathBuf>,

        /// Custom colorscheme name (auto-named from palette if omitted)
        #[arg(long)]
        name: Option<String>,

        /// Deterministic seed (hex or decimal)
        #[arg(long)]
        seed: Option<String>,

        /// Extract mood from an image file
        #[arg(short, long)]
        image: Option<PathBuf>,

        /// Harmony strategy (analogous, split-comp, triadic, warm-cool, mono-accent, tetradic)
        #[arg(long)]
        harmony: Option<String>,

        /// Export a light theme
        #[arg(long)]
        light: bool,

        /// Allow overwriting an existing file at --out
        #[arg(long)]
        force: bool,
    },
}

fn main() -> Result<()> {
    let cli = Cli::parse();

    let seed = parse_optional_seed(cli.seed.as_deref())?;
    let strategy = parse_optional_harmony(cli.harmony.as_deref())?;
    let polarity = if cli.light {
        Some(Polarity::Light)
    } else if cli.dark {
        Some(Polarity::Dark)
    } else {
        None
    };

    match cli.command {
        Some(Commands::Export {
            out,
            name,
            seed: exp_seed,
            image,
            harmony,
            light,
            force,
        }) => {
            return run_headless_export(out, name, exp_seed, image, harmony, light, force);
        }
        Some(Commands::Web {
            port,
            host,
            open,
            dev,
        }) => {
            let app = AppState::new(seed, strategy, polarity, cli.image.as_deref(), cli.nvim)?;
            let dev_dir = if dev {
                Some(PathBuf::from("web"))
            } else {
                None
            };
            return web::run_web_server(
                app,
                web::WebServerConfig {
                    host,
                    port,
                    dev_dir,
                    open_browser: open,
                },
            );
        }
        None => {}
    }

    let mut app = AppState::new(
        seed,
        strategy,
        polarity,
        cli.image.as_deref(),
        cli.nvim,
    )?;

    run_tui(&mut app)
}

fn run_headless_export(
    out: Option<PathBuf>,
    custom_name: Option<String>,
    seed_arg: Option<String>,
    image: Option<PathBuf>,
    harmony_arg: Option<String>,
    light: bool,
    force: bool,
) -> Result<()> {
    let seed = parse_optional_seed(seed_arg.as_deref())?.unwrap_or_else(random_seed);
    let mut cfg = GeneratorConfig::default();
    if let Some(h) = parse_optional_harmony(harmony_arg.as_deref())? {
        cfg.strategy = h;
    }
    if light {
        cfg.polarity = Polarity::Light;
    }

    let locks = LockMask::default();
    let (palette, score, image_source) = if let Some(ref img_path) = image {
        let mood = analyze_image(img_path)?;
        if !light {
            cfg.polarity = mood.suggested_polarity;
        }
        cfg.chroma = mood.mood_chroma;
        let (pal, sc) = synthesize_from_mood(&mood, seed, &cfg, None, &locks);
        (pal, sc, Some(mood.display_name))
    } else {
        let (pal, sc) = generate_palette(seed, &cfg, None, &locks);
        (pal, sc, None)
    };

    let scheme_name = custom_name
        .map(|n| sanitize_scheme_name(&n))
        .unwrap_or_else(|| name_palette(&palette, seed));
    let resolved = ResolvedTheme::compile(&palette);
    let meta = ExportMetadata {
        name: scheme_name.clone(),
        seed,
        strategy: cfg.strategy,
        image_source,
    };

    if out.as_deref().and_then(|p| p.to_str()) == Some("-") {
        print!("{}", render_lua(&resolved, &meta));
        return Ok(());
    }

    let target = out.unwrap_or_else(|| default_export_path(&scheme_name));
    write_lua_file(&target, &resolved, &meta, force)?;
    eprintln!(
        "Exported '{}' ({}, {}, seed #{:08x}, min Lc {:.0}) → {}",
        scheme_name,
        cfg.polarity.label(),
        cfg.strategy.label(),
        seed,
        score.min_apca,
        target.display()
    );
    Ok(())
}

fn parse_optional_seed(raw: Option<&str>) -> Result<Option<u64>> {
    let Some(s) = raw else {
        return Ok(None);
    };
    let trimmed = s
        .trim()
        .trim_start_matches('#')
        .trim_start_matches("0x")
        .trim_start_matches("0X");
    let val = u64::from_str_radix(trimmed, 16)
        .or_else(|_| s.trim().parse::<u64>())
        .with_context(|| format!("invalid seed '{s}' (expected hex or integer)"))?;
    Ok(Some(val))
}

fn parse_optional_harmony(raw: Option<&str>) -> Result<Option<HarmonyStrategy>> {
    let Some(s) = raw else {
        return Ok(None);
    };
    HarmonyStrategy::from_name(s)
        .map(Some)
        .ok_or_else(|| {
            anyhow::anyhow!(
                "unknown harmony '{s}' (valid: analogous, split-comp, triadic, warm-cool, mono-accent, tetradic)"
            )
        })
}

/// RAII guard guaranteeing terminal restoration on normal exit, error, or panic.
struct TerminalGuard {
    terminal: Terminal<CrosstermBackend<Stdout>>,
}

impl TerminalGuard {
    fn enter() -> Result<Self> {
        install_panic_hook();
        enable_raw_mode().context("failed to enable raw terminal mode")?;
        let mut stdout = io::stdout();
        execute!(stdout, EnterAlternateScreen).context("failed to enter alternate screen")?;
        let backend = CrosstermBackend::new(stdout);
        let mut terminal = Terminal::new(backend).context("failed to initialize terminal")?;
        terminal.clear()?;
        Ok(Self { terminal })
    }
}

impl Drop for TerminalGuard {
    fn drop(&mut self) {
        let _ = disable_raw_mode();
        let _ = execute!(self.terminal.backend_mut(), LeaveAlternateScreen);
        let _ = self.terminal.show_cursor();
    }
}

fn install_panic_hook() {
    let prev = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let _ = disable_raw_mode();
        let _ = execute!(io::stdout(), LeaveAlternateScreen);
        prev(info);
    }));
}

fn run_tui(app: &mut AppState) -> Result<()> {
    let mut guard = TerminalGuard::enter()?;

    while !app.should_quit {
        guard.terminal.draw(|frame| ui::render_studio(frame, app))?;

        if event::poll(Duration::from_millis(120))?
            && let Event::Key(key) = event::read()?
            && key.kind == KeyEventKind::Press
        {
            handle_key(app, key);
        }
    }

    Ok(())
}
