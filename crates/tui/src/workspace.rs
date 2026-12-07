//! Akses berkas dan proses yang dibatasi ke root proyek.
//!
//! Semua path dari model diperlakukan relatif terhadap root: path absolut, `..`,
//! dan symlink yang keluar dari root ditolak. Penjelajahan folder mengikuti
//! `.gitignore` di setiap folder dan selalu melewati `.git`, `target`,
//! `node_modules`, `dist`, serta folder cadangan `.sweeper`.

use std::fs;
use std::io::Write;
use std::path::{Component, Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// Folder yang tidak pernah dijelajahi.
const SKIP_DIRS: [&str; 5] = [".git", "target", "node_modules", "dist", ".sweeper"];
/// Batas entri untuk `list_files`.
const MAX_LIST: usize = 500;
/// Batas berkas yang dibaca saat `search_text`.
const MAX_FILES: usize = 4000;
/// Berkas lebih besar dari ini dilewati saat pencarian.
const MAX_SEARCH_BYTES: u64 = 2 * 1024 * 1024;

pub struct Workspace {
    root: PathBuf,
}

impl Workspace {
    pub fn new(root: impl Into<PathBuf>) -> Result<Workspace, String> {
        let root = root
            .into()
            .canonicalize()
            .map_err(|e| format!("root proyek tidak terbaca: {e}"))?;
        if !root.is_dir() {
            return Err(format!("{} bukan folder", root.display()));
        }
        Ok(Workspace { root })
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Path relatif dari model -> path absolut di dalam root.
    pub fn resolve(&self, rel: &str) -> Result<PathBuf, String> {
        let rel = rel.trim();
        let rel = rel.strip_prefix("./").unwrap_or(rel);
        let path = Path::new(rel);
        if path.is_absolute() {
            return Err(format!("path harus relatif terhadap root: {rel}"));
        }
        for part in path.components() {
            match part {
                Component::Normal(_) | Component::CurDir => {}
                _ => return Err(format!("path keluar dari root proyek: {rel}")),
            }
        }
        Ok(self.root.join(path))
    }

    /// Path absolut -> path relatif dengan pemisah `/` untuk ditampilkan ke model.
    pub fn rel(&self, path: &Path) -> String {
        let rel = path.strip_prefix(&self.root).unwrap_or(path);
        let mut out = String::new();
        for part in rel.components() {
            if let Component::Normal(name) = part {
                if !out.is_empty() {
                    out.push('/');
                }
                out.push_str(&name.to_string_lossy());
            }
        }
        out
    }

    /// Isi berkas saat ini, `None` bila berkas belum ada.
    pub fn existing(&self, rel: &str) -> Result<Option<String>, String> {
        let path = self.resolve(rel)?;
        match fs::read(&path) {
            Ok(bytes) => {
                let text = String::from_utf8_lossy(&bytes).to_string();
                if text.contains('\0') {
                    return Err(format!("{} bukan berkas teks", self.rel(&path)));
                }
                Ok(Some(text))
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(format!("tidak bisa membaca {}: {e}", self.rel(&path))),
        }
    }

    pub fn read(&self, rel: &str, offset: usize, limit: usize) -> Result<String, String> {
        let path = self.resolve(rel)?;
        if path.is_dir() {
            return Err(format!(
                "{} adalah folder; pakai list_files",
                self.rel(&path)
            ));
        }
        let Some(text) = self.existing(rel)? else {
            return Err(format!("berkas tidak ditemukan: {rel}"));
        };
        let all: Vec<&str> = text.lines().collect();
        let total = all.len();
        let start = offset.saturating_sub(1).min(total);
        let end = (start + limit.max(1)).min(total);
        let mut out = String::new();
        for (i, line) in all[start..end].iter().enumerate() {
            out.push_str(&format!("{:>5}  {line}\n", start + i + 1));
        }
        if out.is_empty() {
            out.push_str("(tidak ada baris pada rentang ini)\n");
        }
        out.push_str(&format!(
            "--- {}: baris {}-{} dari {}\n",
            self.rel(&path),
            if total == 0 { 0 } else { start + 1 },
            end,
            total
        ));
        Ok(out)
    }

    /// Menulis berkas (membuat folder induk bila perlu).
    pub fn write(&self, rel: &str, content: &str) -> Result<(), String> {
        let path = self.resolve(rel)?;
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("tidak bisa membuat {}: {e}", self.rel(parent)))?;
        }
        fs::write(&path, content)
            .map_err(|e| format!("tidak bisa menulis {}: {e}", self.rel(&path)))
    }

    /// Mencari `find` yang harus muncul tepat satu kali, lalu menggantinya.
    /// Mengembalikan (isi sebelum, isi sesudah).
    pub fn edit(&self, rel: &str, find: &str, replace: &str) -> Result<(String, String), String> {
        if find.is_empty() {
            return Err("potongan yang dicari kosong".into());
        }
        let Some(before) = self.existing(rel)? else {
            return Err(format!("berkas tidak ditemukan: {rel}"));
        };
        let hits = before.matches(find).count();
        if hits == 0 {
            return Err(format!("potongan tidak ditemukan di {rel}"));
        }
        if hits > 1 {
            return Err(format!(
                "potongan muncul {hits} kali di {rel}; sertakan konteks yang lebih unik"
            ));
        }
        let after = before.replacen(find, replace, 1);
        Ok((before, after))
    }

    /// Daftar berkas dan folder, satu entri per baris dengan indentasi.
    pub fn list(&self, rel: &str, depth: usize) -> Result<String, String> {
        let start = self.resolve(rel)?;
        if !start.is_dir() {
            return Err(format!("{} bukan folder", self.rel(&start)));
        }
        let mut lines: Vec<String> = Vec::new();
        let mut patterns: Vec<Pattern> = Vec::new();
        let mut total = 0usize;
        self.walk(
            &start,
            0,
            depth,
            &mut patterns,
            &mut |path, level, is_dir| {
                total += 1;
                if lines.len() >= MAX_LIST {
                    return false;
                }
                let name = path
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_default();
                lines.push(format!(
                    "{}{}{}",
                    "  ".repeat(level),
                    name,
                    if is_dir { "/" } else { "" }
                ));
                true
            },
        )?;
        let mut out = lines.join("\n");
        if !out.is_empty() {
            out.push('\n');
        }
        if total > MAX_LIST {
            out.push_str(&format!("… dipotong; {total} entri ditemukan\n"));
        }
        if out.is_empty() {
            out.push_str("(folder kosong)\n");
        }
        Ok(out)
    }

    /// Cari teks (tidak peka huruf besar/kecil) di berkas proyek.
    pub fn search(&self, query: &str, rel: &str, max: usize) -> Result<String, String> {
        let needle = query.trim().to_lowercase();
        if needle.is_empty() {
            return Err("query pencarian kosong".into());
        }
        let start = self.resolve(rel)?;
        let max = max.clamp(1, 500);
        let mut hits: Vec<String> = Vec::new();
        let mut scanned = 0usize;
        let mut patterns: Vec<Pattern> = Vec::new();
        self.walk(&start, 0, 32, &mut patterns, &mut |path, _level, is_dir| {
            if is_dir || hits.len() >= max || scanned >= MAX_FILES {
                return true;
            }
            let size = fs::metadata(path).map(|m| m.len()).unwrap_or(u64::MAX);
            if size > MAX_SEARCH_BYTES {
                return true;
            }
            scanned += 1;
            let Ok(bytes) = fs::read(path) else {
                return true;
            };
            if bytes.contains(&0) {
                return true;
            }
            let text = String::from_utf8_lossy(&bytes);
            for (i, line) in text.lines().enumerate() {
                if line.to_lowercase().contains(&needle) {
                    hits.push(format!(
                        "{}:{}: {}",
                        self.rel(path),
                        i + 1,
                        line.trim().chars().take(160).collect::<String>()
                    ));
                    if hits.len() >= max {
                        break;
                    }
                }
            }
            true
        })?;
        if hits.is_empty() {
            return Ok(format!("tidak ada hasil untuk \"{query}\"\n"));
        }
        let mut out = hits.join("\n");
        out.push('\n');
        Ok(out)
    }

    /// PATH untuk perintah shell; di Termux `$PREFIX/bin` dipastikan ada supaya gh, git, dan
/// pkg yang terpasang tetap ketemu walau Sweeper dijalankan dari luar shell login.
fn termux_path() -> String {
    let current = std::env::var("PATH").unwrap_or_default();
    let prefix = std::env::var("PREFIX").unwrap_or_else(|_| "/data/data/com.termux/files/usr".into());
    let bin = format!("{prefix}/bin");
    if std::path::Path::new(&bin).is_dir() && !current.split(':').any(|p| p == bin) {
        return format!("{bin}:{current}");
    }
    current
}

/// Menjalankan perintah shell di root dengan batas waktu.
    pub fn run(&self, command: &str, timeout: Duration) -> Result<String, String> {
        if command.trim().is_empty() {
            return Err("perintah kosong".into());
        }
        let mut child = Command::new("sh")
            .arg("-c")
            .arg(command)
            .current_dir(&self.root)
            .env("PATH", Self::termux_path())
            .env("GIT_TERMINAL_PROMPT", "0")
            .env("GH_PROMPT_DISABLED", "1")
            .env("GH_NO_UPDATE_NOTIFIER", "1")
            .env("PAGER", "cat")
            .env("GIT_PAGER", "cat")
            .env("NO_COLOR", "1")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| format!("tidak bisa menjalankan sh -c: {e}"))?;
        let started = Instant::now();
        loop {
            match child.try_wait() {
                Ok(Some(_)) => break,
                Ok(None) => {
                    if started.elapsed() > timeout {
                        let _ = child.kill();
                        let _ = child.wait();
                        return Err(format!(
                            "perintah melewati batas {} detik dan dihentikan",
                            timeout.as_secs()
                        ));
                    }
                    std::thread::sleep(Duration::from_millis(40));
                }
                Err(e) => return Err(format!("gagal menunggu perintah: {e}")),
            }
        }
        let out = child
            .wait_with_output()
            .map_err(|e| format!("gagal membaca keluaran perintah: {e}"))?;
        let mut text = String::from_utf8_lossy(&out.stdout).to_string();
        let err = String::from_utf8_lossy(&out.stderr);
        if !err.trim().is_empty() {
            text.push_str("\n[stderr]\n");
            text.push_str(&err);
        }
        if text.trim().is_empty() {
            text = "(perintah selesai tanpa keluaran)".into();
        }
        if !out.status.success() {
            let code = out
                .status
                .code()
                .map(|c| c.to_string())
                .unwrap_or_else(|| "sinyal".into());
            text.push_str(&format!("\n[exit {code}]"));
        }
        Ok(text)
    }

    /// Membuat arsip ZIP dari folder proyek (mengikuti `.gitignore`).
    pub fn zip_create(&self, archive: &str, source: &str) -> Result<String, String> {
        let archive_path = self.resolve(archive)?;
        let start = self.resolve(source)?;
        let mut files: Vec<(PathBuf, String)> = Vec::new();
        let mut patterns: Vec<Pattern> = Vec::new();
        self.walk(&start, 0, 32, &mut patterns, &mut |path, _level, is_dir| {
            if !is_dir {
                files.push((path.to_path_buf(), self.rel(path)));
            }
            true
        })?;
        if files.is_empty() {
            return Err("tidak ada berkas untuk diarsipkan".into());
        }
        if let Some(parent) = archive_path.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("tidak bisa membuat {}: {e}", self.rel(parent)))?;
        }
        let file = fs::File::create(&archive_path)
            .map_err(|e| format!("tidak bisa membuat {}: {e}", self.rel(&archive_path)))?;
        let mut zip = zip::ZipWriter::new(file);
        let options = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);
        let mut written = 0usize;
        for (path, name) in &files {
            zip.start_file(name.as_str(), options)
                .map_err(|e| format!("gagal menulis {name} ke arsip: {e}"))?;
            let bytes = fs::read(path).map_err(|e| format!("tidak bisa membaca {name}: {e}"))?;
            zip.write_all(&bytes)
                .map_err(|e| format!("gagal menulis {name} ke arsip: {e}"))?;
            written += 1;
        }
        zip.finish()
            .map_err(|e| format!("arsip tidak bisa diselesaikan: {e}"))?;
        Ok(format!(
            "{} berkas diarsipkan ke {}",
            written,
            self.rel(&archive_path)
        ))
    }

    /// Mengekstrak ZIP ke dalam root; entri yang keluar root dilewati.
    pub fn zip_extract(&self, archive: &str, dest: &str) -> Result<String, String> {
        let archive_path = self.resolve(archive)?;
        let dest = self.resolve(dest)?;
        let file = fs::File::open(&archive_path)
            .map_err(|e| format!("tidak bisa membuka {}: {e}", self.rel(&archive_path)))?;
        let mut zip =
            zip::ZipArchive::new(file).map_err(|e| format!("arsip tidak terbaca: {e}"))?;
        fs::create_dir_all(&dest)
            .map_err(|e| format!("tidak bisa membuat {}: {e}", self.rel(&dest)))?;
        let mut written = 0usize;
        let mut skipped = 0usize;
        for i in 0..zip.len() {
            let mut entry = zip
                .by_index(i)
                .map_err(|e| format!("entri arsip {i} tidak terbaca: {e}"))?;
            let Some(name) = entry.enclosed_name().map(|p| p.to_path_buf()) else {
                skipped += 1;
                continue;
            };
            let target = dest.join(&name);
            if entry.is_dir() {
                fs::create_dir_all(&target)
                    .map_err(|e| format!("tidak bisa membuat {}: {e}", self.rel(&target)))?;
                continue;
            }
            if let Some(parent) = target.parent() {
                fs::create_dir_all(parent)
                    .map_err(|e| format!("tidak bisa membuat {}: {e}", self.rel(parent)))?;
            }
            let mut out = fs::File::create(&target)
                .map_err(|e| format!("tidak bisa menulis {}: {e}", self.rel(&target)))?;
            std::io::copy(&mut entry, &mut out)
                .map_err(|e| format!("gagal mengekstrak {}: {e}", self.rel(&target)))?;
            written += 1;
        }
        let mut msg = format!("{written} berkas diekstrak ke {}", self.rel(&dest));
        if skipped > 0 {
            msg.push_str(&format!(
                "; {skipped} entri dilewati karena path tidak aman"
            ));
        }
        Ok(msg)
    }

    /// Penjelajahan rekursif yang menghormati `.gitignore` di tiap folder.
    fn walk(
        &self,
        dir: &Path,
        level: usize,
        max_depth: usize,
        patterns: &mut Vec<Pattern>,
        visit: &mut impl FnMut(&Path, usize, bool) -> bool,
    ) -> Result<(), String> {
        let mark = patterns.len();
        patterns.extend(load_gitignore(dir, &self.root));
        let entries = match fs::read_dir(dir) {
            Ok(e) => e,
            Err(_) => {
                patterns.truncate(mark);
                return Ok(());
            }
        };
        let mut items: Vec<PathBuf> = entries.filter_map(|e| e.ok().map(|e| e.path())).collect();
        items.sort();
        for path in items {
            let name = path
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_default();
            let is_dir = path.is_dir();
            if is_dir && SKIP_DIRS.contains(&name.as_str()) {
                continue;
            }
            if is_ignored(patterns, &self.rel(&path), is_dir) {
                continue;
            }
            if !visit(&path, level, is_dir) {
                break;
            }
            if is_dir && level < max_depth {
                self.walk(&path, level + 1, max_depth, patterns, visit)?;
            }
        }
        patterns.truncate(mark);
        Ok(())
    }
}

/// Satu baris `.gitignore` yang sudah disederhanakan.
struct Pattern {
    /// Folder pemilik `.gitignore`, relatif terhadap root (kosong = root).
    base: String,
    glob: String,
    dir_only: bool,
    negate: bool,
    /// Pola dengan `/` di tengah dianggap tertambat di folder `.gitignore`.
    anchored: bool,
}

fn load_gitignore(dir: &Path, root: &Path) -> Vec<Pattern> {
    let path = dir.join(".gitignore");
    let Ok(text) = fs::read_to_string(&path) else {
        return vec![];
    };
    let base = dir
        .strip_prefix(root)
        .map(|p| {
            p.components()
                .map(|c| c.as_os_str().to_string_lossy().to_string())
                .collect::<Vec<_>>()
                .join("/")
        })
        .unwrap_or_default();
    let mut out = Vec::new();
    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let mut glob = line.to_string();
        let negate = glob.starts_with('!');
        if negate {
            glob.remove(0);
        }
        let dir_only = glob.ends_with('/');
        let glob = glob.trim_end_matches('/').to_string();
        let glob = glob.strip_prefix('/').unwrap_or(&glob).to_string();
        if glob.is_empty() {
            continue;
        }
        let anchored = glob.contains('/');
        out.push(Pattern {
            base: base.clone(),
            glob,
            dir_only,
            negate,
            anchored,
        });
    }
    out
}

fn is_ignored(patterns: &[Pattern], rel: &str, is_dir: bool) -> bool {
    let mut ignored = false;
    for p in patterns {
        let rest = if p.base.is_empty() {
            rel
        } else if let Some(rest) = rel.strip_prefix(&p.base).and_then(|r| r.strip_prefix('/')) {
            rest
        } else {
            continue;
        };
        let matched = if p.anchored {
            glob_match(&p.glob, rest)
        } else {
            rest.split('/').any(|part| glob_match(&p.glob, part))
        };
        if matched && (!p.dir_only || is_dir) {
            ignored = !p.negate;
        }
    }
    ignored
}

/// Pencocokan glob gaya `.gitignore`: `*` tidak melewati `/`, `**` melewati segmen.
fn glob_match(pattern: &str, text: &str) -> bool {
    let tokens = tokenize(pattern);
    let chars: Vec<char> = text.chars().collect();
    let mut memo = vec![vec![None; chars.len() + 1]; tokens.len() + 1];
    go(&tokens, &chars, 0, 0, &mut memo)
}

#[derive(Clone, Copy, PartialEq)]
enum Tok {
    One,
    Any,
    AnyDeep,
    Char(char),
}

fn tokenize(pattern: &str) -> Vec<Tok> {
    let mut out = Vec::new();
    let mut chars = pattern.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '*' if chars.peek() == Some(&'*') => {
                chars.next();
                out.push(Tok::AnyDeep);
            }
            '*' => out.push(Tok::Any),
            '?' => out.push(Tok::One),
            other => out.push(Tok::Char(other)),
        }
    }
    out
}

fn go(
    tokens: &[Tok],
    text: &[char],
    i: usize,
    j: usize,
    memo: &mut Vec<Vec<Option<bool>>>,
) -> bool {
    if let Some(done) = memo[i][j] {
        return done;
    }
    let result = if i == tokens.len() {
        j == text.len()
    } else {
        match tokens[i] {
            Tok::Char(c) => j < text.len() && c == text[j] && go(tokens, text, i + 1, j + 1, memo),
            Tok::One => j < text.len() && go(tokens, text, i + 1, j + 1, memo),
            // `*` boleh cocok dengan nol atau lebih karakter, tetapi tidak melewati `/`.
            Tok::Any => {
                go(tokens, text, i + 1, j, memo)
                    || (j < text.len() && text[j] != '/' && go(tokens, text, i, j + 1, memo))
            }
            Tok::AnyDeep => {
                go(tokens, text, i + 1, j, memo)
                    || (j < text.len() && go(tokens, text, i, j + 1, memo))
            }
        }
    };
    memo[i][j] = Some(result);
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "sweeper-ws-{name}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos()
        ));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn glob_matches_gitignore_style() {
        assert!(glob_match("*.log", "a.log"));
        assert!(glob_match("*.log", "catatan.log"));
        assert!(!glob_match("*.log", "a.txt"));
        assert!(!glob_match("a/*.log", "a/b/c.log"));
        assert!(
            !glob_match("src/*.rs", "src/a/b.rs"),
            "satu * tidak melewati /"
        );
        assert!(glob_match("src/**/b.rs", "src/a/b.rs"));
        assert!(glob_match("**/node_modules", "a/node_modules"));
    }

    #[test]
    fn resolve_rejects_paths_outside_root() {
        let root = temp("root");
        let ws = Workspace::new(&root).unwrap();
        assert!(ws.resolve("src/main.rs").unwrap().starts_with(&root));
        assert!(ws.resolve("./a.txt").is_ok());
        assert!(ws.resolve("../luar.txt").is_err());
        assert!(ws.resolve("/etc/passwd").is_err());
        assert!(ws.resolve("src/../../luar.txt").is_err());
        fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn read_and_edit_report_line_numbers_and_context() {
        let root = temp("baca");
        let ws = Workspace::new(&root).unwrap();
        ws.write("a.txt", "satu\ndua\ntiga\n").unwrap();
        let out = ws.read("a.txt", 2, 1).unwrap();
        assert!(out.contains("2  dua"));
        assert!(out.contains("baris 2-2 dari 3"));

        let (before, after) = ws.edit("a.txt", "dua", "dua-puluh").unwrap();
        assert_eq!(before, "satu\ndua\ntiga\n");
        assert_eq!(after, "satu\ndua-puluh\ntiga\n");

        assert!(ws.edit("a.txt", "satu", "x").is_ok());
        fs::write(root.join("b.txt"), "kembar kembar\n").unwrap();
        assert!(ws
            .edit("b.txt", "kembar", "x")
            .unwrap_err()
            .contains("2 kali"));
        assert!(ws
            .edit("a.txt", "tidak-ada", "x")
            .unwrap_err()
            .contains("tidak ditemukan"));
        fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn list_and_search_respect_gitignore_and_skip_dirs() {
        let root = temp("jelajah");
        let ws = Workspace::new(&root).unwrap();
        ws.write("src/main.rs", "fn main() {}\n").unwrap();
        ws.write("catatan.log", "isi rahasia\n").unwrap();
        ws.write("target/hasil.bin", "x\n").unwrap();
        ws.write(".git/config", "x\n").unwrap();
        fs::write(root.join(".gitignore"), "*.log\ntarget/\n").unwrap();

        let list = ws.list("", 4).unwrap();
        assert!(list.contains("main.rs"));
        assert!(!list.contains("catatan.log"), "gitignore dipatuhi");
        assert!(!list.contains("target"));
        assert!(
            !list.lines().any(|l| l.trim() == ".git/"),
            "folder .git dilewati"
        );

        let found = ws.search("rahasia", "", 50).unwrap();
        assert!(
            found.contains("tidak ada hasil"),
            "berkas terabaikan tidak dicari"
        );
        let found = ws.search("main", "", 50).unwrap();
        assert!(found.contains("src/main.rs:1"));
        fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn zip_round_trip_stays_inside_root() {
        let root = temp("zip");
        let ws = Workspace::new(&root).unwrap();
        ws.write("paket/a.txt", "satu\n").unwrap();
        ws.zip_create("arsip.zip", "paket").unwrap();
        fs::remove_dir_all(root.join("paket")).unwrap();
        let msg = ws.zip_extract("arsip.zip", "keluar").unwrap();
        assert!(msg.contains("1 berkas"));
        assert!(ws
            .read("keluar/paket/a.txt", 1, 10)
            .unwrap()
            .contains("satu"));
        assert!(ws.zip_extract("../arsip.zip", "x").is_err());
        fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn run_disables_interactive_prompts_for_gh_and_git() {
        let dir = std::env::temp_dir().join(format!("sweeper-env-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let ws = Workspace::new(&dir).unwrap();
        let out = ws
            .run("echo $GIT_TERMINAL_PROMPT $GH_PROMPT_DISABLED $PAGER", Duration::from_secs(5))
            .unwrap();
        assert!(out.contains("0 1 cat"), "{out}");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn run_command_captures_output_and_timeout() {
        let root = temp("jalan");
        let ws = Workspace::new(&root).unwrap();
        let out = ws.run("echo halo", Duration::from_secs(5)).unwrap();
        assert!(out.contains("halo"));
        let err = ws.run("sleep 5", Duration::from_millis(200)).unwrap_err();
        assert!(err.contains("batas"));
        let failed = ws.run("exit 3", Duration::from_secs(5)).unwrap();
        assert!(failed.contains("[exit 3]"));
        fs::remove_dir_all(&root).ok();
    }
}
