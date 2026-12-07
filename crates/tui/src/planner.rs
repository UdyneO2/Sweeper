//! Perencana lokal tanpa token: sebelum model dipanggil, Sweeper menyusun peta proyek,
//! kandidat berkas dari kata kunci prompt, dan daftar tool CLI yang tersedia. Model langsung
//! tahu harus mulai dari mana, jadi putaran `list_files`/`search_text` yang mengulang seluruh
//! riwayat sebagai input berkurang. Riwayat lama juga dipangkas sebelum dikirim ulang.

use crate::workspace::Workspace;
use std::collections::BTreeMap;
use sweeper_core::ai::ChatTurn;

/// Batas karakter blok konteks (kira-kira 700 token).
const MAX_CONTEXT: usize = 2800;
/// Batas karakter hasil tool lama di riwayat.
const OLD_OUTPUT: usize = 240;
/// Jumlah giliran terakhir yang dibiarkan utuh.
const KEEP_RECENT: usize = 8;
/// Tool CLI yang dilaporkan bila ada di PATH.
const CLI_TOOLS: [&str; 14] = [
    "gh", "git", "cargo", "rustc", "node", "npm", "python", "pip", "rg", "curl", "jq", "make", "pkg",
    "termux-open",
];
const STOP: [&str; 38] = [
    "yang", "dan", "di", "ke", "dari", "untuk", "dengan", "ini", "itu", "tolong", "buat", "buatkan",
    "ubah", "ganti", "tambah", "tambahkan", "perbaiki", "agar", "supaya", "pada", "atau", "saya",
    "kamu", "bisa", "mau", "the", "and", "for", "with", "this", "that", "fix", "add", "make",
    "please", "file", "berkas", "kode",
];

/// Kata kunci pencarian dari prompt: token path/identifier, urut kemunculan, tanpa duplikat.
pub fn keywords(prompt: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for raw in prompt.split(|c: char| !(c.is_alphanumeric() || matches!(c, '_' | '-' | '.' | '/'))) {
        let word = raw.trim_matches(|c: char| matches!(c, '.' | '-' | '/'));
        if word.chars().count() < 3 {
            continue;
        }
        let lower = word.to_lowercase();
        if STOP.contains(&lower.as_str()) || out.contains(&lower) {
            continue;
        }
        out.push(lower);
        if out.len() >= 4 {
            break;
        }
    }
    out
}

/// Nama tool CLI yang ada di PATH, tanpa menjalankan proses apa pun.
pub fn available_tools() -> Vec<&'static str> {
    let path = std::env::var("PATH").unwrap_or_default();
    let dirs: Vec<std::path::PathBuf> = std::env::split_paths(&path).collect();
    CLI_TOOLS
        .iter()
        .copied()
        .filter(|name| dirs.iter().any(|d| d.join(name).is_file()))
        .collect()
}

/// Kandidat berkas: urut berdasarkan jumlah kata kunci yang cocok, lengkap dengan satu baris cuplikan.
fn candidates(ws: &Workspace, words: &[String]) -> Vec<(String, usize, String)> {
    let mut score: BTreeMap<String, (usize, String)> = BTreeMap::new();
    for word in words {
        let Ok(found) = ws.search(word, ".", 60) else { continue };
        let mut seen: Vec<String> = Vec::new();
        for line in found.lines() {
            let mut parts = line.splitn(3, ':');
            let (Some(path), Some(_), Some(text)) = (parts.next(), parts.next(), parts.next()) else {
                continue;
            };
            if seen.iter().any(|p| p == path) {
                continue;
            }
            seen.push(path.to_string());
            let entry = score.entry(path.to_string()).or_insert((0, text.trim().to_string()));
            entry.0 += 1;
        }
    }
    let mut list: Vec<(String, usize, String)> =
        score.into_iter().map(|(p, (n, t))| (p, n, t)).collect();
    list.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    list.truncate(6);
    list
}

fn clip(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        return text.to_string();
    }
    let mut out: String = text.chars().take(max).collect();
    out.push('…');
    out
}

/// Blok konteks yang ditempel di depan prompt. `first` true saat riwayat masih kosong:
/// hanya saat itu peta proyek dan daftar tool disertakan, sisanya hanya kandidat berkas.
pub fn context(ws: &Workspace, prompt: &str, first: bool) -> String {
    let words = keywords(prompt);
    let found = candidates(ws, &words);
    let mut out = String::new();
    if first {
        if let Ok(tree) = ws.list(".", 2) {
            out.push_str("Peta proyek:\n");
            out.push_str(&clip(&tree, 1200));
            out.push('\n');
        }
        let tools = available_tools();
        if !tools.is_empty() {
            out.push_str(&format!(
                "Tool CLI siap pakai lewat run_command: {}.\n",
                tools.join(", ")
            ));
        }
    }
    if !found.is_empty() {
        out.push_str("Kandidat berkas (dari kata kunci prompt):\n");
        for (path, hits, text) in &found {
            out.push_str(&format!("- {path} ({hits} kata cocok): {}\n", clip(text, 90)));
        }
    }
    if out.is_empty() {
        return String::new();
    }
    clip(&out, MAX_CONTEXT)
}

/// Prompt untuk model: konteks lokal di depan, tugas pengguna di bawah.
pub fn wrap_prompt(ws: &Workspace, prompt: &str, first: bool) -> String {
    let ctx = context(ws, prompt, first);
    if ctx.is_empty() {
        return prompt.to_string();
    }
    format!(
        "[Konteks otomatis dari Sweeper, gunakan sebagai titik awal dan jangan diulang ke pengguna]\n{ctx}\n[Tugas]\n{prompt}"
    )
}

/// Memangkas riwayat lama agar tidak dikirim penuh tiap putaran: hasil tool panjang di luar
/// giliran terakhir dipotong, teks asisten panjang diringkas ke awalnya.
pub fn compact(turns: &[ChatTurn]) -> Vec<ChatTurn> {
    let cut = turns.len().saturating_sub(KEEP_RECENT);
    turns
        .iter()
        .enumerate()
        .map(|(i, turn)| {
            if i >= cut {
                return turn.clone();
            }
            match turn {
                ChatTurn::Tool { call_id, name, output } if output.chars().count() > OLD_OUTPUT => {
                    ChatTurn::Tool {
                        call_id: call_id.clone(),
                        name: name.clone(),
                        output: format!("{}\n[dipangkas dari riwayat]", clip(output, OLD_OUTPUT)),
                    }
                }
                ChatTurn::Assistant { text, calls } if text.chars().count() > 600 => {
                    ChatTurn::Assistant { text: clip(text, 600), calls: calls.clone() }
                }
                ChatTurn::User(text) if text.starts_with("[Konteks otomatis") => {
                    let task = text.split("[Tugas]\n").nth(1).unwrap_or(text);
                    ChatTurn::User(task.to_string())
                }
                other => other.clone(),
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn project(tag: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("sweeper-plan-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("src")).unwrap();
        fs::write(dir.join("src/login.rs"), "fn login() {}\nfn logout() {}\n").unwrap();
        fs::write(dir.join("src/main.rs"), "fn main() { login(); }\n").unwrap();
        fs::write(dir.join("README.md"), "proyek contoh\n").unwrap();
        dir
    }

    #[test]
    fn keywords_skip_filler_and_dedupe() {
        let k = keywords("Tolong perbaiki login di src/login.rs dan login lagi");
        assert_eq!(k, vec!["login", "src/login.rs", "lagi"]);
    }

    #[test]
    fn context_lists_candidate_files_ranked() {
        let dir = project("rank");
        let ws = Workspace::new(&dir).unwrap();
        let ctx = context(&ws, "perbaiki login dan logout", true);
        assert!(ctx.contains("Peta proyek"), "{ctx}");
        assert!(ctx.contains("src/login.rs"), "{ctx}");
        let first = ctx.find("src/login.rs").unwrap();
        let second = ctx.find("src/main.rs").unwrap_or(usize::MAX);
        assert!(first < second, "login.rs cocok dua kata, harus lebih dulu: {ctx}");
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn follow_up_skips_map_and_tools() {
        let dir = project("follow");
        let ws = Workspace::new(&dir).unwrap();
        let ctx = context(&ws, "ubah login", false);
        assert!(!ctx.contains("Peta proyek"));
        assert!(ctx.contains("src/login.rs"));
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn smalltalk_adds_nothing_after_first_turn() {
        let dir = project("talk");
        let ws = Workspace::new(&dir).unwrap();
        assert_eq!(wrap_prompt(&ws, "terima kasih", false), "terima kasih");
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn context_is_capped() {
        let dir = project("cap");
        for i in 0..200 {
            fs::write(dir.join(format!("berkas_panjang_nomor_{i}.txt")), "login\n").unwrap();
        }
        let ws = Workspace::new(&dir).unwrap();
        assert!(context(&ws, "login", true).chars().count() <= MAX_CONTEXT + 1);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn compact_trims_old_tool_output_but_keeps_recent() {
        let big = "x".repeat(2000);
        let mut turns = vec![ChatTurn::User("[Konteks otomatis dari Sweeper]\nbanyak\n[Tugas]\nawal".into())];
        turns.push(ChatTurn::Tool { call_id: "1".into(), name: "read_file".into(), output: big.clone() });
        for i in 0..KEEP_RECENT - 1 {
            turns.push(ChatTurn::User(format!("p{i}")));
        }
        turns.push(ChatTurn::Tool { call_id: "2".into(), name: "read_file".into(), output: big.clone() });
        let out = compact(&turns);
        assert_eq!(out.len(), turns.len());
        assert_eq!(out[0], ChatTurn::User("awal".into()));
        match &out[1] {
            ChatTurn::Tool { output, .. } => assert!(output.len() < 400 && output.contains("dipangkas")),
            _ => panic!(),
        }
        match out.last().unwrap() {
            ChatTurn::Tool { output, .. } => assert_eq!(output.len(), 2000),
            _ => panic!(),
        }
    }
}
