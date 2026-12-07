//! Antarmuka satu kolom bergaya Claude Code: banner, transkrip dengan penanda `●` dan `⎿`,
//! diff berwarna, kotak input berbingkai, pencacah kerja, dan footer yang bisa diketuk.

use crate::app::{App, Setup, SetupField};
use crate::approver::{Ask, AskKind};
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span, Text};
use ratatui::widgets::{Block, BorderType, Borders, Clear, Paragraph, Wrap};
use ratatui::Frame;

const BG: Color = Color::Rgb(10, 10, 10);
const PANEL: Color = Color::Rgb(20, 20, 20);
const ELEMENT: Color = Color::Rgb(30, 30, 30);
const USER_BG: Color = Color::Rgb(42, 36, 32);
const TEXT: Color = Color::Rgb(240, 234, 226);
const MUTED: Color = Color::Rgb(150, 140, 130);
const ACCENT: Color = Color::Rgb(250, 178, 131);
const ERROR: Color = Color::Rgb(224, 108, 117);
const OK: Color = Color::Rgb(127, 216, 143);
const WARN: Color = Color::Rgb(224, 175, 104);
const BORDER: Color = Color::Rgb(84, 76, 68);
/// Oranye rubah: maskot, penanda aktif, kursor pilihan.
const FOX: Color = Color::Rgb(250, 140, 60);
const ADD_BG: Color = Color::Rgb(22, 52, 30);
const DEL_BG: Color = Color::Rgb(64, 26, 30);
const FOX_ART: [&str; 3] = [" /\\_/\\ ", "( o.o )", " > ^ < "];
const SPINNER: [&str; 6] = ["·", "✢", "✳", "✶", "✻", "✽"];

/// Tombol di footer: bisa diketuk (mouse/touch Termux) atau diketik.
/// Label tanpa garis miring; perintah lengkap ada di menu yang dibuka dengan HOME.
pub fn hints(auto: bool) -> [&'static str; 5] {
    ["model", "chain", "api", "help", if auto { "AUTO ON" } else { "AUTO OFF" }]
}

/// Menu yang dibuka dengan tombol HOME: (perintah, keterangan).
pub const COMMANDS: [(&str, &str); 15] = [
    ("/setup", "panel provider, model, base URL, API key"),
    ("/model", "lihat atau ganti model sesi ini"),
    ("/models", "ambil daftar model dari provider"),
    ("/api", "panel API key atau simpan key langsung"),
    ("/key", "simpan key provider cadangan"),
    ("/agent", "lihat atau ganti agen aktif"),
    ("/chain", "urutan auto-switch dan cooldown"),
    ("/switch", "nyalakan atau matikan auto-switch"),
    ("/offline", "mode air-gapped (cache model & prompt)"),
    ("/auto", "isi rekomendasi prompt"),
    ("/report", "tulis laporan Markdown sesi ini"),
    ("/undo", "batalkan perubahan berkas terakhir"),
    ("/clear", "kosongkan percakapan"),
    ("/help", "bantuan lengkap"),
    ("/quit", "keluar"),
];
/// Indeks tombol pada panel setelan.
pub const SETUP_SAVE: usize = 4;
pub const SETUP_CANCEL: usize = 5;

pub fn draw(f: &mut Frame, app: &App) {
    let area = f.area();
    if area.width < 40 || area.height < 12 {
        draw_too_small(f, area);
        return;
    }
    if let Some(ask) = &app.ask {
        draw_ask(f, app, ask, area);
        return;
    }
    let chunks = rows(area, input_lines(app));
    draw_transcript(f, app, chunks[0]);
    draw_activity(f, app, chunks[1]);
    draw_input(f, app, chunks[2]);
    draw_footer(f, app, chunks[3]);
    if let Some(setup) = &app.setup {
        draw_setup(f, setup, app.models_fetching, area);
    }
    if app.menu.is_some() {
        draw_menu(f, app, area);
    }
}

/// Pesan sopan bila terminal di bawah ukuran minimum.
fn draw_too_small(f: &mut Frame, area: Rect) {
    let text = "Terminal terlalu kecil. Minimal 40x12. Perbesar jendela.";
    f.render_widget(
        Paragraph::new(text)
            .style(Style::default().fg(MUTED))
            .alignment(ratatui::layout::Alignment::Center),
        area,
    );
}

/// Jumlah baris isi kotak input (1 sampai 4).
fn input_lines(app: &App) -> u16 {
    (app.input.split('\n').count() as u16).clamp(1, 4)
}

/// Transkrip, pencacah, kotak input berbingkai, footer.
fn rows(area: Rect, input_lines: u16) -> Vec<Rect> {
    Layout::vertical([
        Constraint::Min(3),
        Constraint::Length(1),
        Constraint::Length(input_lines + 2),
        Constraint::Length(1),
    ])
    .split(area)
    .to_vec()
}

fn clip_chars(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        return text.to_string();
    }
    let mut out: String = text.chars().take(max.saturating_sub(1)).collect();
    out.push('…');
    out
}

/// Banner pembuka berbingkai; ikut tergulir bersama transkrip.
fn banner_lines(app: &App, width: u16) -> Vec<Line<'static>> {
    let inner = (width.saturating_sub(4) as usize).clamp(24, 60);
    let model = if app.config.model.trim().is_empty() {
        "(model belum diisi)".to_string()
    } else {
        app.config.model.trim().to_string()
    };
    let rows = [
        format!("Sweeper v{}", env!("CARGO_PKG_VERSION")),
        format!("{} / {}", app.config.provider.id(), model),
        format!(
            "auto-switch {}",
            if app.config.auto_switch { "aktif" } else { "mati" }
        ),
        app.config.root.clone(),
    ];
    let border = Style::default().fg(FOX);
    let mut lines = vec![Line::from(Span::styled(
        format!("╭{}╮", "─".repeat(inner + 2)),
        border,
    ))];
    for (i, row) in rows.iter().enumerate() {
        let art = FOX_ART.get(i.wrapping_sub(1)).copied().unwrap_or("       ");
        let art = format!("{art:<7}");
        let text_width = inner.saturating_sub(9);
        let text = clip_chars(row, text_width);
        let pad = text_width.saturating_sub(text.chars().count());
        let text_style = if i == 0 {
            Style::default().fg(TEXT).add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(MUTED)
        };
        lines.push(Line::from(vec![
            Span::styled("│ ", border),
            Span::styled(art, Style::default().fg(FOX)),
            Span::raw("  "),
            Span::styled(text, text_style),
            Span::raw(" ".repeat(pad)),
            Span::styled(" │", border),
        ]));
    }
    lines.push(Line::from(Span::styled(
        format!("╰{}╯", "─".repeat(inner + 2)),
        border,
    )));
    lines.push(Line::from(Span::styled(
        " Tulis tujuanmu, Sweeper pilih berkasnya. HOME: menu",
        Style::default().fg(MUTED),
    )));
    lines.push(Line::from(""));
    lines
}

/// Satu pesan menjadi beberapa baris bergaya.
/// Bungkus kata per kata ke lebar tertentu; dipakai agar baris lanjutan rata dengan teks, bukan penanda.
fn wrap(text: &str, width: usize) -> Vec<String> {
    let width = width.max(8);
    let mut out = Vec::new();
    for raw in text.lines() {
        let mut cur = String::new();
        for word in raw.split(' ') {
            let w = word.chars().count();
            let c = cur.chars().count();
            if c > 0 && c + 1 + w > width {
                out.push(std::mem::take(&mut cur));
            }
            if w > width {
                let chars: Vec<char> = word.chars().collect();
                for chunk in chars.chunks(width) {
                    if !cur.is_empty() {
                        out.push(std::mem::take(&mut cur));
                    }
                    cur = chunk.iter().collect();
                }
                continue;
            }
            if !cur.is_empty() {
                cur.push(' ');
            }
            cur.push_str(word);
        }
        out.push(cur);
    }
    if out.is_empty() {
        out.push(String::new());
    }
    out
}

fn message_lines(m: &crate::app::Message, width: usize) -> Vec<Line<'static>> {
    let mut out: Vec<Line<'static>> = vec![];
    let dot = |color: Color| Span::styled("● ", Style::default().fg(color));
    match m.who {
        "kamu" => {
            for (i, l) in m.text.lines().enumerate() {
                let prefix = if i == 0 { "> " } else { "  " };
                out.push(Line::from(vec![
                    Span::styled(prefix, Style::default().fg(MUTED).bg(USER_BG)),
                    Span::styled(format!("{l} "), Style::default().fg(TEXT).bg(USER_BG)),
                ]));
            }
            out.push(Line::from(""));
        }
        "call" => {
            let (name, rest) = m.text.split_once('(').unwrap_or((m.text.as_str(), ""));
            let rest = if rest.is_empty() { String::new() } else { format!("({rest}") };
            out.push(Line::from(vec![
                dot(FOX),
                Span::styled(name.to_string(), Style::default().fg(TEXT).add_modifier(Modifier::BOLD)),
                Span::styled(rest, Style::default().fg(MUTED)),
            ]));
        }
        "result" | "error" => {
            let color = if m.who == "error" { ERROR } else { MUTED };
            for (i, l) in wrap(&m.text, width.saturating_sub(5)).into_iter().enumerate() {
                let prefix = if i == 0 { "  ⎿  " } else { "     " };
                out.push(Line::from(vec![
                    Span::styled(prefix, Style::default().fg(MUTED)),
                    Span::styled(l, Style::default().fg(color)),
                ]));
            }
            if m.text.is_empty() {
                out.push(Line::from(Span::styled("  ⎿  (kosong)", Style::default().fg(MUTED))));
            }
            out.push(Line::from(""));
        }
        "diff" => {
            for (i, l) in m.text.lines().enumerate() {
                let prefix = if i == 0 { "  ⎿  " } else { "     " };
                let style = diff_style(l, i == 0);
                out.push(Line::from(vec![
                    Span::styled(prefix, Style::default().fg(MUTED)),
                    Span::styled(l.to_string(), style),
                ]));
            }
            out.push(Line::from(""));
        }
        "switch" => {
            for (i, l) in wrap(&m.text, width.saturating_sub(5)).into_iter().enumerate() {
                out.push(Line::from(vec![
                    Span::styled(if i == 0 { "  ⇄ " } else { "    " }, Style::default().fg(WARN)),
                    Span::styled(l, Style::default().fg(WARN)),
                ]));
            }
            out.push(Line::from(""));
        }
        _ => {
            let error = m.text.starts_with("Gagal");
            let color = if error { ERROR } else { TEXT };
            for (i, l) in wrap(&m.text, width.saturating_sub(2)).into_iter().enumerate() {
                let prefix = if i == 0 {
                    dot(if error { ERROR } else { TEXT })
                } else {
                    Span::raw("  ")
                };
                out.push(Line::from(vec![prefix, Span::styled(l, Style::default().fg(color))]));
            }
            out.push(Line::from(""));
        }
    }
    out
}

fn diff_style(line: &str, header: bool) -> Style {
    if header {
        return Style::default().fg(MUTED);
    }
    match line.chars().next() {
        Some('+') => Style::default().fg(OK).bg(ADD_BG),
        Some('-') => Style::default().fg(ERROR).bg(DEL_BG),
        Some('…') => Style::default().fg(MUTED),
        _ => Style::default().fg(MUTED),
    }
}

fn draw_transcript(f: &mut Frame, app: &App, area: Rect) {
    let mut lines: Vec<Line> = vec![];
    for m in &app.messages {
        if m.who == "banner" {
            lines.extend(banner_lines(app, area.width));
        } else {
            lines.extend(message_lines(m, area.width as usize));
        }
    }
    let total = Paragraph::new(Text::from(lines.clone()))
        .wrap(Wrap { trim: false })
        .line_count(area.width.max(1));
    let scroll_y = if app.scroll == u16::MAX {
        total.saturating_sub(area.height as usize) as u16
    } else {
        app.scroll.min(total.saturating_sub(1) as u16)
    };
    f.render_widget(
        Paragraph::new(Text::from(lines))
            .wrap(Wrap { trim: false })
            .scroll((scroll_y, 0))
            .style(Style::default().fg(TEXT)),
        area,
    );
}

/// Kata kerja untuk tool yang sedang berjalan.
fn verb(tool: &str) -> &'static str {
    match tool {
        "Read" => "Membaca",
        "Write" => "Menulis",
        "Update" => "Mengubah",
        "List" => "Menelusuri",
        "Search" => "Mencari",
        "Fetch" => "Mengambil",
        "Zip" => "Mengarsip",
        "Bash" => "Menjalankan",
        _ => "Bekerja",
    }
}

/// Label fase kerja: kata kerja tool terakhir bila sedang menjalankan tool, selain itu "Berpikir".
fn phase(app: &App) -> String {
    match app.messages.last() {
        Some(m) if m.who == "call" => {
            let name = m.text.split('(').next().unwrap_or("");
            format!("{}…", verb(name))
        }
        _ => "Berpikir…".to_string(),
    }
}

/// Teks dengan kilau oranye yang bergerak dari kiri ke kanan.
fn shimmer(text: &str, tick: usize) -> Vec<Span<'static>> {
    let chars: Vec<char> = text.chars().collect();
    let span = chars.len() + 6;
    let center = tick % span;
    chars
        .iter()
        .enumerate()
        .map(|(i, c)| {
            let d = (i as isize - center as isize + 3).unsigned_abs();
            let color = match d {
                0 => Color::Rgb(255, 224, 190),
                1 => Color::Rgb(255, 190, 120),
                2 => FOX,
                _ => Color::Rgb(176, 98, 44),
            };
            Span::styled(c.to_string(), Style::default().fg(color))
        })
        .collect()
}

/// Animasi saat AI berpikir atau menjalankan tool, atau status terakhir bila diam.
fn draw_activity(f: &mut Frame, app: &App, area: Rect) {
    let line = if let Some(since) = app.busy_since {
        let ms = since.elapsed().as_millis() as usize;
        let secs = ms / 1000;
        let mut spans = vec![Span::styled(
            format!(" {} ", SPINNER[(ms / 120) % SPINNER.len()]),
            Style::default().fg(FOX),
        )];
        spans.extend(shimmer(&phase(app), ms / 90));
        spans.push(Span::styled(format!(" {secs}d"), Style::default().fg(MUTED)));
        if secs >= 8 {
            spans.push(Span::styled(" · Ctrl+C batal", Style::default().fg(MUTED)));
        }
        Line::from(spans)
    } else if app.status != "siap" {
        Line::from(Span::styled(format!(" {}", app.status), Style::default().fg(MUTED)))
    } else {
        Line::from("")
    };
    f.render_widget(Paragraph::new(line), area);
}

fn draw_input(f: &mut Frame, app: &App, area: Rect) {
    let border = if app.busy_since.is_some() { BORDER } else { FOX };
    let block = Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(border));
    let inner = block.inner(area);
    f.render_widget(block, area);
    f.render_widget(
        Paragraph::new(">").style(Style::default().fg(FOX).add_modifier(Modifier::BOLD)),
        Rect::new(inner.x, inner.y, 1, 1),
    );
    let text_rect = Rect::new(inner.x + 2, inner.y, inner.width.saturating_sub(2), inner.height);
    if app.input.is_empty() {
        f.render_widget(
            Paragraph::new("Tulis tugas…  ·  HOME: menu").style(Style::default().fg(MUTED)),
            text_rect,
        );
    } else {
        let cursor_line = app.input_cursor_line();
        let scroll_y = cursor_line.saturating_sub(inner.height.max(1) as usize - 1) as u16;
        let scroll_x = app.input_cursor_col().saturating_sub(text_rect.width.max(1) as usize - 1) as u16;
        f.render_widget(
            Paragraph::new(app.input.as_str())
                .style(Style::default().fg(TEXT))
                .scroll((scroll_y, scroll_x)),
            text_rect,
        );
    }
    if app.setup.is_none() {
        let line = app.input_cursor_line();
        let scroll_y = line.saturating_sub(inner.height.max(1) as usize - 1);
        let scroll_x = app.input_cursor_col().saturating_sub(text_rect.width.max(1) as usize - 1);
        let x = text_rect.x + (app.input_cursor_col() - scroll_x) as u16;
        let y = inner.y + (line - scroll_y) as u16;
        f.set_cursor_position((x.min(text_rect.right().saturating_sub(1)), y));
    }
}

/// Footer: tombol ketuk di kiri, rute model di kanan bila muat.
fn draw_footer(f: &mut Frame, app: &App, area: Rect) {
    let mut used = 0u16;
    for (rect, label) in hint_rects(f.area(), input_lines(app), app.config.auto_switch) {
        f.render_widget(
            Paragraph::new(label).style(
                Style::default()
                    .fg(match label {
                        "AUTO ON" => OK,
                        "AUTO OFF" => WARN,
                        _ => MUTED,
                    })
                    .add_modifier(Modifier::UNDERLINED),
            ),
            rect,
        );
        used = rect.x + rect.width - area.x;
    }
    let model = if app.config.model.trim().is_empty() {
        "(model belum diisi)"
    } else {
        app.config.model.trim()
    };
    let right = format!(
        "{}/{}{} ",
        app.config.provider.id(),
        model,
        if app.config.auto_switch { " ⇄" } else { "" }
    );
    let width = right.chars().count() as u16;
    if used + 2 + width <= area.width {
        f.render_widget(
            Paragraph::new(right).alignment(ratatui::layout::Alignment::Right).style(Style::default().fg(MUTED)),
            area,
        );
    }
}

/// Kotak tombol ketuk berurutan dari kiri di baris footer.
pub fn hint_rects(area: Rect, input_lines: u16, auto: bool) -> Vec<(Rect, &'static str)> {
    let row = rows(area, input_lines)[3];
    let mut x = row.x + 1;
    let mut out = Vec::new();
    for label in hints(auto) {
        let width = label.chars().count() as u16;
        if x + width > row.x + row.width {
            break;
        }
        out.push((Rect::new(x, row.y, width, 1), label));
        x += width + 2;
    }
    out
}

/// Tombol yang berada di posisi ketukan, bila ada. Toleran satu sel di kiri-kanan untuk jari.
pub fn hint_at(area: Rect, input_lines: u16, auto: bool, col: u16, row: u16) -> Option<&'static str> {
    hint_rects(area, input_lines, auto)
        .into_iter()
        .find(|(r, _)| col + 1 >= r.x && col <= r.x + r.width && row == r.y)
        .map(|(_, label)| label)
}

/// Panel menu perintah: kotak tengah berisi daftar perintah dan petunjuk.
fn menu_panel(area: Rect) -> Rect {
    let width = area.width.min(56);
    let height = area.height.min(COMMANDS.len() as u16 + 3);
    Rect::new(
        area.x + area.width.saturating_sub(width) / 2,
        area.y + area.height.saturating_sub(height) / 2,
        width,
        height,
    )
}

fn menu_inner(area: Rect) -> Rect {
    let panel = menu_panel(area);
    Rect::new(
        panel.x + 1,
        panel.y + 1,
        panel.width.saturating_sub(2),
        panel.height.saturating_sub(2),
    )
}

/// Kotak tiap baris perintah di menu.
pub fn menu_item_rects(area: Rect) -> Vec<(Rect, usize)> {
    let inner = menu_inner(area);
    COMMANDS
        .iter()
        .enumerate()
        .filter_map(|(index, _)| {
            let y = inner.y + 1 + index as u16;
            (y < inner.y + inner.height).then(|| (Rect::new(inner.x, y, inner.width, 1), index))
        })
        .collect()
}

/// Baris menu yang berada di posisi ketukan.
pub fn menu_item_at(area: Rect, col: u16, row: u16) -> Option<usize> {
    menu_item_rects(area)
        .into_iter()
        .find(|(r, _)| row == r.y && col >= r.x && col < r.x + r.width)
        .map(|(_, index)| index)
}

/// Panel menu yang dibuka dengan HOME: daftar perintah, sorotan, dan petunjuk.
fn draw_menu(f: &mut Frame, app: &App, area: Rect) {
    let panel = menu_panel(area);
    f.render_widget(Clear, panel);
    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(Style::default().fg(FOX))
        .title(Span::styled(
            " Menu perintah ",
            Style::default().fg(ACCENT).add_modifier(Modifier::BOLD),
        ))
        .style(Style::default().bg(PANEL));
    let inner = block.inner(panel);
    f.render_widget(block, panel);
    f.render_widget(
        Paragraph::new("↑↓ pilih · Enter jalankan · Esc tutup")
            .style(Style::default().fg(MUTED).bg(PANEL)),
        Rect::new(inner.x, inner.y, inner.width, 1),
    );
    let cursor = app.menu.unwrap_or(0);
    for (rect, index) in menu_item_rects(area) {
        let (name, desc) = COMMANDS[index];
        let selected = index == cursor;
        let line = Line::from(vec![
            Span::styled(
                if selected { " ❯ " } else { "   " },
                Style::default().fg(FOX),
            ),
            Span::styled(
                format!("{name:<10}"),
                Style::default()
                    .fg(if selected { TEXT } else { MUTED })
                    .add_modifier(if selected {
                        Modifier::BOLD
                    } else {
                        Modifier::empty()
                    }),
            ),
            Span::styled(desc.to_string(), Style::default().fg(MUTED)),
        ]);
        let style = if selected {
            Style::default().bg(ELEMENT)
        } else {
            Style::default().bg(PANEL)
        };
        f.render_widget(Paragraph::new(line).style(style), rect);
    }
}

/// Panel setelan: kotak tengah berisi empat baris isian dan dua tombol.
fn setup_panel(area: Rect) -> Rect {
    let width = area.width.min(64);
    let height = area.height.min(13);
    Rect::new(
        area.x + area.width.saturating_sub(width) / 2,
        area.y + area.height.saturating_sub(height) / 2,
        width,
        height,
    )
}

fn setup_inner(area: Rect) -> Rect {
    let panel = setup_panel(area);
    Rect::new(
        panel.x + 1,
        panel.y + 1,
        panel.width.saturating_sub(2),
        panel.height.saturating_sub(2),
    )
}

/// Kotak tiap baris isian (0..4) lalu tombol simpan dan batal.
pub fn setup_field_rects(area: Rect) -> Vec<(Rect, usize)> {
    let inner = setup_inner(area);
    let mut out = Vec::new();
    for (index, _) in SetupField::ALL.iter().enumerate() {
        let y = inner.y + 1 + index as u16;
        if y + 4 < inner.y + inner.height {
            out.push((Rect::new(inner.x, y, inner.width, 1), index));
        }
    }
    let y = inner.y + inner.height.saturating_sub(2);
    let save_width = inner.width.min(20);
    out.push((Rect::new(inner.x, y, save_width, 1), SETUP_SAVE));
    if inner.width > save_width + 2 {
        out.push((
            Rect::new(inner.x + save_width + 2, y, inner.width - save_width - 2, 1),
            SETUP_CANCEL,
        ));
    }
    out
}

/// Baris atau tombol panel setelan yang berada di posisi ketukan.
pub fn setup_field_at(area: Rect, col: u16, row: u16) -> Option<usize> {
    setup_field_rects(area)
        .into_iter()
        .find(|(r, _)| row == r.y && col >= r.x && col < r.x + r.width)
        .map(|(_, index)| index)
}

fn draw_setup(f: &mut Frame, setup: &Setup, fetching: bool, area: Rect) {
    let panel = setup_panel(area);
    f.render_widget(Clear, panel);
    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(Style::default().fg(BORDER))
        .title(Span::styled(
            " Setelan provider, model, API key ",
            Style::default().fg(ACCENT),
        ))
        .style(Style::default().bg(PANEL));
    let inner = block.inner(panel);
    f.render_widget(block, panel);

    f.render_widget(
        Paragraph::new("Tab/↓ pindah · ←/→ provider · Enter simpan · Esc batal")
            .style(Style::default().fg(MUTED).bg(PANEL)),
        Rect::new(inner.x, inner.y, inner.width, 1),
    );

    for (rect, index) in setup_field_rects(area)
        .into_iter()
        .filter(|(_, index)| *index < SetupField::ALL.len())
    {
        let field = SetupField::ALL[index];
        let value = match field {
            SetupField::Provider => setup.provider.label().to_string(),
            SetupField::Model => {
                if setup.model.trim().is_empty() {
                    "(belum diisi)".to_string()
                } else if let Some(pos) = setup.models.iter().position(|m| *m == setup.model) {
                    format!("‹ {} ›  {}/{}", setup.model, pos + 1, setup.models.len())
                } else {
                    setup.model.clone()
                }
            }
            SetupField::BaseUrl => {
                if setup.base_url.trim().is_empty() {
                    format!("(bawaan: {})", setup.provider.default_base())
                } else {
                    setup.base_url.clone()
                }
            }
            SetupField::ApiKey => setup.masked(),
        };
        let selected = setup.field == field;
        let marker = if selected { "▸ " } else { "  " };
        let line = Line::from(vec![
            Span::styled(marker, Style::default().fg(ACCENT)),
            Span::styled(format!("{:<9}: ", field.label()), Style::default().fg(MUTED)),
            Span::styled(
                value,
                Style::default()
                    .fg(if selected { TEXT } else { MUTED })
                    .add_modifier(if selected {
                        Modifier::BOLD
                    } else {
                        Modifier::empty()
                    }),
            ),
        ]);
        let style = if selected {
            Style::default().bg(ELEMENT)
        } else {
            Style::default().bg(PANEL)
        };
        let area = Rect::new(rect.x, rect.y, rect.width, 1);
        f.render_widget(Paragraph::new(line).style(style), area);
    }

    let error_y = inner.y + 5;
    let hint = if fetching {
        Some("mengambil daftar model…".to_string())
    } else if setup.error.is_some() {
        None
    } else if setup.field == SetupField::Model && !setup.models.is_empty() {
        Some(format!("←/→ pilih dari {} model, atau ketik nama sendiri", setup.models.len()))
    } else if setup.models.is_empty() {
        Some("Tab ke Model untuk mengambil daftar, atau ketik manual".to_string())
    } else {
        Some(format!("{} model tersedia", setup.models.len()))
    };
    if let Some(hint) = hint {
        f.render_widget(
            Paragraph::new(hint).style(Style::default().fg(if fetching { FOX } else { MUTED }).bg(PANEL)),
            Rect::new(inner.x, error_y, inner.width, 1),
        );
    }
    if let Some(error) = &setup.error {
        f.render_widget(
            Paragraph::new(error.as_str()).style(Style::default().fg(ERROR).bg(PANEL)),
            Rect::new(inner.x, error_y, inner.width, 1),
        );
    }

    for (rect, index) in setup_field_rects(area)
        .into_iter()
        .filter(|(_, index)| *index >= SETUP_SAVE)
    {
        let (text, style) = if index == SETUP_SAVE {
            (
                "[ Simpan (Enter) ]",
                Style::default().fg(BG).bg(ACCENT),
            )
        } else {
            (
                "[ Batal (Esc) ]",
                Style::default().fg(TEXT).bg(ELEMENT),
            )
        };
        f.render_widget(Paragraph::new(text).style(style), rect);
    }
}

/// Tata letak panel konfirmasi: kotak diff, pertanyaan, tiga pilihan, petunjuk.
fn ask_rows(area: Rect) -> Vec<Rect> {
    Layout::vertical([
        Constraint::Min(3),
        Constraint::Length(1),
        Constraint::Length(3),
        Constraint::Length(1),
    ])
    .split(area)
    .to_vec()
}

/// Pilihan (0..3) yang berada di posisi ketukan pada panel konfirmasi.
pub fn ask_option_at(area: Rect, col: u16, row: u16) -> Option<usize> {
    let opts = ask_rows(area)[2];
    if col < opts.x || col >= opts.x + opts.width || row < opts.y || row >= opts.y + opts.height {
        return None;
    }
    Some((row - opts.y) as usize)
}

/// Panel konfirmasi memenuhi layar, bergaya pilihan bernomor.
fn draw_ask(f: &mut Frame, app: &App, ask: &Ask, area: Rect) {
    let chunks = ask_rows(area);
    let mut lines: Vec<Line> = Vec::new();
    let (title, question) = match ask.kind {
        AskKind::File => (
            format!(" {}({}) ", if ask.detail == "berkas baru" { "Write" } else { "Update" }, ask.target),
            "Terapkan perubahan ini?",
        ),
        AskKind::Command => (" Bash ".to_string(), "Jalankan perintah ini?"),
    };
    if ask.kind == AskKind::Command {
        lines.push(Line::from(Span::styled(
            format!("$ {}", ask.detail),
            Style::default().fg(TEXT).add_modifier(Modifier::BOLD),
        )));
        lines.push(Line::from(Span::styled(
            format!("di {}", ask.target),
            Style::default().fg(MUTED),
        )));
    } else {
        lines.push(Line::from(Span::styled(ask.detail.clone(), Style::default().fg(MUTED))));
    }
    for line in &ask.diff {
        lines.push(Line::from(Span::styled(line.clone(), diff_style(line, false))));
    }
    if ask.kind == AskKind::File && ask.diff.is_empty() {
        lines.push(Line::from(Span::styled("(tidak ada perubahan teks)", Style::default().fg(MUTED))));
    }
    f.render_widget(
        Paragraph::new(Text::from(lines))
            .block(
                Block::default()
                    .borders(Borders::ALL)
                    .border_type(BorderType::Rounded)
                    .border_style(Style::default().fg(FOX))
                    .title(Span::styled(title, Style::default().fg(FOX).add_modifier(Modifier::BOLD))),
            )
            .wrap(Wrap { trim: false })
            .scroll((if app.scroll == u16::MAX { 0 } else { app.scroll }, 0)),
        chunks[0],
    );
    f.render_widget(
        Paragraph::new(format!(" {question}")).style(Style::default().fg(TEXT).add_modifier(Modifier::BOLD)),
        chunks[1],
    );
    let options = ["Ya", "Ya, izinkan semua sisanya sesi ini", "Tidak"];
    let option_lines: Vec<Line> = options
        .iter()
        .enumerate()
        .map(|(i, text)| {
            let selected = app.ask_cursor == i;
            let style = if selected { Style::default().fg(FOX) } else { Style::default().fg(MUTED) };
            Line::from(Span::styled(
                format!(" {} {}. {}", if selected { "❯" } else { " " }, i + 1, text),
                style,
            ))
        })
        .collect();
    f.render_widget(Paragraph::new(Text::from(option_lines)), chunks[2]);
    f.render_widget(
        Paragraph::new(" ↑↓ pilih · Enter jalankan · y/a/n · PgUp/PgDn gulir diff")
            .style(Style::default().fg(MUTED)),
        chunks[3],
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::{tool_label, App, Setup, SetupField};
    use crate::config::Config;
    use ratatui::backend::TestBackend;
    use ratatui::Terminal;
    use sweeper_core::model::Provider;

    fn screen_sized(app: &App, w: u16, h: u16) -> String {
        let mut terminal = Terminal::new(TestBackend::new(w, h)).unwrap();
        terminal.draw(|f| draw(f, app)).unwrap();
        let buffer = terminal.backend().buffer();
        let mut out = String::new();
        for (index, cell) in buffer.content.iter().enumerate() {
            out.push_str(cell.symbol());
            if (index + 1) % buffer.area.width as usize == 0 {
                out.push('\n');
            }
        }
        out
    }

    fn screen(app: &App) -> String {
        screen_sized(app, 80, 24)
    }

    fn app() -> App {
        let config = Config {
            provider: Provider::Groq,
            model: "contoh".into(),
            root: ".".into(),
            ..Default::default()
        };
        App::new(config)
    }

    #[test]
    fn draws_banner_input_box_and_footer_buttons() {
        let text = screen(&app());
        assert!(text.contains("Sweeper v"), "{text}");
        assert!(text.contains("groq / contoh"));
        assert!(text.contains("auto-switch aktif"));
        assert!(text.contains("╭") && text.contains("╰"), "kotak input berbingkai");
        assert!(text.contains("Tulis tugas"));
        for hint in ["model", "chain", "api", "help"] {
            assert!(text.contains(hint), "{hint}: {text}");
        }
        assert!(!text.contains("/model"), "footer tanpa garis miring: {text}");
        assert!(text.contains("groq/contoh"), "rute di footer: {text}");
    }

    #[test]
    fn footer_hides_route_on_narrow_terminal() {
        let text = screen_sized(&app(), 40, 14);
        assert!(text.contains("model"));
        assert!(!text.contains("groq/contoh"), "{text}");
    }

    #[test]
    fn tool_calls_results_and_switches_use_claude_code_markers() {
        let mut a = app();
        a.messages.push(crate::app::Message { who: "kamu", text: "ubah judul".into() });
        a.messages.push(crate::app::Message { who: "call", text: "Update(src/main.rs)".into() });
        a.messages.push(crate::app::Message { who: "diff", text: "Diterapkan: src/main.rs (+1 -1)\n-lama\n+baru".into() });
        a.messages.push(crate::app::Message { who: "switch", text: "Groq / m: kuota/limit habis, pindah ke Cerebras / n".into() });
        a.messages.push(crate::app::Message { who: "sweeper", text: "Selesai.".into() });
        let text = screen(&a);
        assert!(text.contains("> ubah judul"), "{text}");
        assert!(text.contains("● Update(src/main.rs)"), "{text}");
        assert!(text.contains("⎿  Diterapkan: src/main.rs"), "{text}");
        assert!(text.contains("⇄ Groq / m"), "{text}");
        assert!(text.contains("● Selesai."), "{text}");
    }

    #[test]
    fn busy_after_tool_call_names_the_action() {
        let mut a = app();
        a.busy_since = Some(std::time::Instant::now());
        a.messages.push(crate::app::Message { who: "call", text: "Update(src/a.rs)".into() });
        assert!(screen(&a).contains("Mengubah…"));
    }

    #[test]
    fn home_menu_lists_commands_without_slash_in_footer() {
        let mut a = app();
        a.menu = Some(0);
        let text = screen(&a);
        assert!(text.contains("Menu perintah"), "{text}");
        assert!(text.contains("/models"), "{text}");
        assert!(text.contains("/api"), "{text}");
        assert!(text.contains("❯ /setup"), "{text}");
        let area = Rect::new(0, 0, 80, 24);
        let (rect, index) = menu_item_rects(area)[2];
        assert_eq!(index, 2);
        assert_eq!(menu_item_at(area, rect.x + 1, rect.y), Some(2));
    }

    #[test]
    fn auto_label_follows_switch_state() {
        let mut a = app();
        assert!(screen(&a).contains("AUTO ON"));
        a.config.auto_switch = false;
        assert!(screen(&a).contains("AUTO OFF"));
    }

    #[test]
    fn model_row_shows_position_in_fetched_list() {
        let mut a = app();
        a.setup = Some(Setup {
            provider: Provider::Groq,
            model: "b".into(),
            base_url: String::new(),
            api_key: String::new(),
            field: SetupField::Model,
            error: None,
            models: vec!["a".into(), "b".into(), "c".into()],
        });
        let text = screen(&a);
        assert!(text.contains("‹ b ›  2/3"), "{text}");
        assert!(text.contains("pilih dari 3 model"), "{text}");
    }

    #[test]
    fn busy_shows_spinner_with_seconds() {
        let mut a = app();
        a.busy_since = Some(std::time::Instant::now());
        let text = screen(&a);
        assert!(text.contains("Berpikir…"), "{text}");
    }

    #[test]
    fn ask_panel_shows_numbered_options_and_diff() {
        let mut a = app();
        a.ask = Some(Ask {
            kind: AskKind::File,
            target: "src/lib.rs".into(),
            detail: "ubah berkas".into(),
            diff: vec!["-lama".into(), "+baru".into()],
        });
        a.ask_cursor = 1;
        let text = screen(&a);
        assert!(text.contains("Update(src/lib.rs)"), "{text}");
        assert!(text.contains("Terapkan perubahan ini?"));
        assert!(text.contains("1. Ya"));
        assert!(text.contains("❯ 2. Ya, izinkan semua sisanya"), "{text}");
        assert!(text.contains("3. Tidak"));
        let area = Rect::new(0, 0, 80, 24);
        let first = ask_rows(area)[2].y;
        assert_eq!(ask_option_at(area, 5, first), Some(0));
        assert_eq!(ask_option_at(area, 5, first + 2), Some(2));
        assert_eq!(ask_option_at(area, 5, 0), None);
    }

    #[test]
    fn hint_tap_is_forgiving_by_one_cell() {
        let area = Rect::new(0, 0, 80, 24);
        let (rect, label) = hint_rects(area, 1, true)[0];
        assert_eq!(hint_at(area, 1, true, rect.x, rect.y), Some(label));
        assert_eq!(hint_at(area, 1, true, rect.x.saturating_sub(1), rect.y), Some(label));
    }

    #[test]
    fn draws_setup_panel_with_masked_key() {
        let mut a = app();
        a.setup = Some(Setup {
            provider: Provider::OpenRouter,
            model: "m:free".into(),
            base_url: String::new(),
            api_key: "12345678".into(),
            field: SetupField::ApiKey,
            error: Some("contoh galat".into()),
            models: vec![],
        });
        let text = screen(&a);
        assert!(text.contains("Setelan provider"));
        assert!(text.contains("••••••••"), "key disamarkan: {text}");
        assert!(!text.contains("12345678"));
        assert!(text.contains("contoh galat"));
        assert!(text.contains("Simpan"));
    }

    #[test]
    fn label_helper_maps_tool_names() {
        assert_eq!(tool_label("edit_file"), "Update");
        assert_eq!(tool_label("run_command"), "Bash");
        assert_eq!(tool_label("lain"), "lain");
    }
}


#[cfg(test)]
mod wrap_tests {
    use super::wrap;

    #[test]
    fn wrap_breaks_on_words_and_long_tokens() {
        assert_eq!(wrap("satu dua tiga", 8), vec!["satu dua", "tiga"]);
        assert_eq!(wrap("abcdefghijkl", 8), vec!["abcdefgh", "ijkl"]);
        assert_eq!(wrap("", 8), vec![String::new()]);
    }
}
