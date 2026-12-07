//! `sweeper` — Mode Code di terminal Termux.
//!
//! Perintah:
//! - `sweeper` (atau `sweeper --root DIR`) menjalankan TUI di folder proyek.
//! - `sweeper init` membuat `~/.config/sweeper/config.json` (0600).
//! - `sweeper config` menampilkan path dan isi config tanpa API key.

mod app;
mod approver;
mod backup;
mod config;
mod diff;
mod planner;
mod store;
mod toolbox;
mod ui;
mod workspace;

use app::App;
use crossterm::event::{
    self, DisableMouseCapture, EnableMouseCapture, Event, KeyCode, KeyEvent, KeyEventKind,
    KeyModifiers, MouseButton, MouseEvent, MouseEventKind,
};
use crossterm::execute;
use crossterm::terminal::{
    disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen,
};
use ratatui::backend::CrosstermBackend;
use ratatui::Terminal;
use std::io::{self, Stdout};
use std::path::PathBuf;
use std::time::Duration;
use sweeper_core::tools::Decision;

const HELP: &str = "\
sweeper: agen coding di terminal

Cukup tulis tujuanmu. Sweeper memilih berkas sendiri, mengubahnya di folder proyek,
lalu menjalankan tes. Sebelum model dipanggil, perencana lokal menyusun peta proyek dan
kandidat berkas supaya token input dan output tetap kecil.

Pemakaian:
  sweeper [--root DIR]   buka TUI di folder proyek (bawaan: folder saat ini)
  sweeper init           buat config 0600 di ~/.config/sweeper/config.json
  sweeper config         tampilkan path dan isi config (API key disamarkan)

Env yang menimpa API key: SWEEPER_<PROVIDER>_KEY, mis. SWEEPER_GROQ_KEY,
SWEEPER_CEREBRAS_KEY, SWEEPER_GEMINI_KEY, SWEEPER_OPENROUTER_KEY.

Di dalam TUI:
  Enter kirim, PageUp/PageDown gulir, Ctrl+C keluar.
  Perubahan berkas dan perintah shell dikonfirmasi: panah + Enter, atau
  y setujui, a setujui semua sisanya, n tolak.
  /switch [on|off]       auto-switch provider saat kuota habis
  /chain [reset]         lihat rantai provider dan cooldown-nya
  /key <provider> <key> [model]   tambah provider cadangan
  /agent [id], /model [nama], /models, /api [key], /setup
  Di /setup: ←/→ pada Provider mengambil daftar model, ←/→ pada Model memilihnya.
  Tekan HOME untuk membuka menu perintah (/models, /api, /chain, dan lainnya).
  Tombol AUTO ON/OFF di footer mengganti auto-switch.
  /report menulis laporan Markdown, /undo mengembalikan perubahan berkas terakhir.

Tool Termux: model bisa memakai gh, git, cargo, rg, jq, curl dan lainnya lewat
perintah shell. Perintah tidak interaktif dan selalu minta konfirmasi.

Sentuh (Termux): ketuk tombol di footer, geser untuk menggulir, ketuk pilihan
pada panel konfirmasi.

Sesi JSON dan laporan Markdown disimpan di ~/.local/share/sweeper/
(sessions/ dan reports/); XDG_DATA_HOME dipakai bila absolut.";

fn main() -> io::Result<()> {
    let mut root = String::new();
    let mut command: Option<String> = None;
    let mut udyne = false;
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "init" | "config" => command = Some(arg),
            "--root" => root = args.next().unwrap_or_default(),
            "--udyne" => udyne = true,
            "-h" | "--help" => {
                println!("{HELP}");
                return Ok(());
            }
            other => {
                eprintln!("argumen tidak dikenal: {other}\n\n{HELP}");
                std::process::exit(2);
            }
        }
    }

    let mut cfg = match config::Config::load() {
        Ok(c) => c,
        Err(e) => {
            eprintln!("{e}");
            std::process::exit(1);
        }
    };

    match command.as_deref() {
        Some("init") => return init(&mut cfg),
        Some("config") => return show_config(&cfg),
        _ => {}
    }

    if !root.trim().is_empty() {
        cfg.root = root;
    }
    let dir = if cfg.root.trim().is_empty() {
        std::env::current_dir()?
    } else {
        PathBuf::from(cfg.root.trim())
    };
    let dir = match dir.canonicalize() {
        Ok(d) if d.is_dir() => d,
        _ => {
            eprintln!("folder proyek tidak ditemukan: {}", dir.display());
            std::process::exit(1);
        }
    };
    cfg.root = dir.display().to_string();
    run(cfg, udyne)
}

fn init(cfg: &mut config::Config) -> io::Result<()> {
    let path = config::config_path();
    if path.exists() {
        println!("Config sudah ada: {}", path.display());
        println!("Tidak ditimpa. Sunting langsung berkasnya.");
        return Ok(());
    }
    match cfg.save() {
        Ok(path) => {
            println!("Config dibuat: {}", path.display());
            println!("Isi provider, model, dan api_key, lalu jalankan `sweeper`.");
        }
        Err(e) => {
            eprintln!("{e}");
            std::process::exit(1);
        }
    }
    Ok(())
}

fn show_config(cfg: &config::Config) -> io::Result<()> {
    let path = config::config_path();
    println!("Path: {}", path.display());
    if !path.exists() {
        println!("Belum ada; jalankan `sweeper init`.");
        return Ok(());
    }
    let key = cfg.api_key();
    let key_state = if key.is_empty() {
        "kosong".to_string()
    } else {
        format!("terisi ({} karakter)", key.chars().count())
    };
    println!("provider: {}", cfg.provider.id());
    println!("auto-switch: {}", if cfg.auto_switch { "aktif" } else { "mati" });
    println!(
        "model: {}",
        if cfg.model.is_empty() {
            "(kosong)"
        } else {
            &cfg.model
        }
    );
    println!("base_url: {}", cfg.base_url());
    println!("api_key: {key_state}");
    println!(
        "root: {}",
        if cfg.root.is_empty() {
            "(folder saat ini)"
        } else {
            &cfg.root
        }
    );
    Ok(())
}

fn setup_terminal() -> io::Result<Terminal<CrosstermBackend<Stdout>>> {
    enable_raw_mode()?;
    let mut out = io::stdout();
    // Mouse capture membuat ketukan dan geser di Termux menjadi event.
    execute!(out, EnterAlternateScreen, EnableMouseCapture)?;
    Terminal::new(CrosstermBackend::new(out))
}

fn restore_terminal() -> io::Result<()> {
    disable_raw_mode()?;
    execute!(io::stdout(), DisableMouseCapture, LeaveAlternateScreen)?;
    Ok(())
}

fn run(cfg: config::Config, udyne: bool) -> io::Result<()> {
    let mut terminal = setup_terminal()?;
    let mut app = App::new(cfg);
    if udyne {
        app.activate_agent("udyne");
    }
    let result = event_loop(&mut terminal, &mut app);
    let saved = app.finish();
    let restored = restore_terminal();
    match saved {
        Ok(Some(path)) => println!("Laporan sesi: {}", path.display()),
        Ok(None) => {}
        Err(e) => eprintln!("Gagal menyimpan sesi: {e}"),
    }
    result.and(restored)
}

fn event_loop(terminal: &mut Terminal<CrosstermBackend<Stdout>>, app: &mut App) -> io::Result<()> {
    loop {
        terminal.draw(|f| ui::draw(f, app))?;
        app.poll();
        if app.quit {
            return Ok(());
        }
        if !event::poll(Duration::from_millis(100))? {
            continue;
        }
        match event::read()? {
            Event::Key(key) if key.kind == KeyEventKind::Press => handle_key(app, key),
            Event::Mouse(mouse) => {
                let size = terminal.size()?;
                let area = ratatui::layout::Rect::new(0, 0, size.width, size.height);
                handle_mouse(app, area, mouse);
            }
            _ => {}
        }
    }
}

/// Ketukan memilih tombol/baris panel; geser menggulir transkrip.
fn handle_mouse(app: &mut App, area: ratatui::layout::Rect, mouse: MouseEvent) {
    match mouse.kind {
        MouseEventKind::ScrollUp => {
            app.scroll = if app.scroll == u16::MAX {
                u16::MAX.saturating_sub(3)
            } else {
                app.scroll.saturating_sub(3)
            };
        }
        MouseEventKind::ScrollDown => {
            if app.scroll != u16::MAX {
                app.scroll = app.scroll.saturating_add(3);
            }
        }
        MouseEventKind::Down(MouseButton::Left) => app.tap(area, mouse.column, mouse.row),
        _ => {}
    }
}

fn handle_key(app: &mut App, key: KeyEvent) {
    if key.modifiers.contains(KeyModifiers::CONTROL)
        && matches!(key.code, KeyCode::Char('c') | KeyCode::Char('q'))
    {
        app.quit = true;
        return;
    }
    if app.ask.is_some() {
        match key.code {
            KeyCode::Char('y') | KeyCode::Char('Y') | KeyCode::Char('1') => {
                app.answer(Decision::Approve)
            }
            KeyCode::Char('a') | KeyCode::Char('A') | KeyCode::Char('2') => {
                app.answer(Decision::AllowSession)
            }
            KeyCode::Char('n') | KeyCode::Char('N') | KeyCode::Char('3') | KeyCode::Esc => {
                app.answer(Decision::Deny)
            }
            KeyCode::Enter => app.choose_ask(),
            KeyCode::Up => app.ask_cursor = app.ask_cursor.saturating_sub(1),
            KeyCode::Down => app.ask_cursor = (app.ask_cursor + 1).min(2),
            KeyCode::PageUp => app.scroll = app.scroll.saturating_sub(10),
            KeyCode::PageDown => app.scroll = app.scroll.saturating_add(10),
            _ => {}
        }
        return;
    }
    if app.setup.is_some() {
        app.setup_key(key.code);
        return;
    }
    if app.menu.is_some() {
        app.menu_key(key.code);
        return;
    }
    match key.code {
        KeyCode::Esc => app.quit = true,
        KeyCode::Enter => {
            if key.modifiers.contains(KeyModifiers::CONTROL)
                || key.modifiers.contains(KeyModifiers::ALT)
                || key.modifiers.contains(KeyModifiers::SHIFT)
            {
                app.input_newline();
            } else {
                app.submit();
            }
        }
        KeyCode::Backspace => app.input_backspace(),
        KeyCode::Delete => app.input_delete(),
        KeyCode::Left => app.input_move_left(),
        KeyCode::Right => app.input_move_right(),
        KeyCode::Up => {
            if app.input.is_empty() {
                app.scroll = if app.scroll == u16::MAX {
                    u16::MAX.saturating_sub(1)
                } else {
                    app.scroll.saturating_sub(1)
                };
            } else {
                app.input_move_up();
            }
        }
        KeyCode::Down => {
            if app.input.is_empty() {
                app.scroll = if app.scroll == u16::MAX {
                    u16::MAX
                } else {
                    app.scroll.saturating_add(1)
                };
            } else {
                app.input_move_down();
            }
        }
        KeyCode::PageUp => {
            app.scroll = if app.scroll == u16::MAX {
                u16::MAX.saturating_sub(10)
            } else {
                app.scroll.saturating_sub(10)
            };
        }
        KeyCode::PageDown => {
            app.scroll = if app.scroll == u16::MAX {
                u16::MAX
            } else {
                app.scroll.saturating_add(10)
            };
        }
        KeyCode::End => app.scroll = u16::MAX,
        KeyCode::Home => app.toggle_menu(),
        KeyCode::Char(c) => app.input_insert(c),
        _ => {}
    }
}
