//! Penyimpanan sesi Mode Code dan laporan Markdown di `~/.local/share/sweeper/`.
//!
//! Sesi ditulis sebagai JSON (`sessions/<waktu>.json`) dan laporan sebagai
//! `reports/<waktu>.md`. `XDG_DATA_HOME` dihormati bila absolut. Berkas dibuat 0600
//! karena isinya percakapan dan potongan kode pengguna.

use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

/// Satu baris percakapan yang ikut disimpan.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Note {
    pub who: String,
    pub text: String,
}

/// Satu sesi Mode Code: identitas, agen/model yang dipakai, dan isi percakapan.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Record {
    pub id: String,
    /// Waktu mulai dalam detik epoch.
    pub started: u64,
    pub root: String,
    pub agent: String,
    pub provider: String,
    pub model: String,
    pub notes: Vec<Note>,
}

fn home() -> PathBuf {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."))
}

/// Folder data: `~/.local/share/sweeper`, menghormati `XDG_DATA_HOME`.
pub fn data_dir() -> PathBuf {
    let base = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .unwrap_or_else(|| home().join(".local").join("share"));
    base.join("sweeper")
}

/// Folder data khusus mode Udyne (TTS teks): `~/.local/share/sweeper/udyne`.
pub fn udyne_data_dir() -> PathBuf {
    data_dir().join("udyne")
}

/// Cooldown failover yang bertahan antar sesi.
pub fn load_cooldowns(dir: &Path) -> sweeper_core::failover::Cooldowns {
    std::fs::read_to_string(dir.join("cooldowns.json"))
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default()
}

pub fn save_cooldowns(dir: &Path, c: &sweeper_core::failover::Cooldowns) {
    if std::fs::create_dir_all(dir).is_ok() {
        if let Ok(text) = serde_json::to_string(c) {
            let _ = std::fs::write(dir.join("cooldowns.json"), text);
        }
    }
}

/// Detik epoch sekarang; 0 bila jam perangkat sebelum 1970.
pub fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Nama berkas dan id sesi: `YYYY-MM-DD-HHMMSS` (UTC).
pub fn stamp(secs: u64) -> String {
    let (y, mo, d, h, mi, s) = civil(secs);
    format!("{y:04}-{mo:02}-{d:02}-{h:02}{mi:02}{s:02}")
}

/// Waktu yang mudah dibaca, juga UTC karena alat ini tidak mengenal zona waktu.
pub fn human(secs: u64) -> String {
    let (y, mo, d, h, mi, s) = civil(secs);
    format!("{y:04}-{mo:02}-{d:02} {h:02}:{mi:02}:{s:02} UTC")
}

fn civil(secs: u64) -> (i64, i64, i64, u64, u64, u64) {
    let days = (secs / 86_400) as i64;
    let rest = secs % 86_400;
    let (y, mo, d) = civil_from_days(days);
    (y, mo, d, rest / 3600, rest % 3600 / 60, rest % 60)
}

/// Algoritma Howard Hinnant: hari sejak 1970-01-01 menjadi tahun, bulan, tanggal.
fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + if m <= 2 { 1 } else { 0 };
    (y, m, d)
}

fn write_secure(dir: &Path, name: &str, body: &str) -> Result<PathBuf, String> {
    fs::create_dir_all(dir).map_err(|e| format!("tidak bisa membuat {}: {e}", dir.display()))?;
    let path = dir.join(name);
    fs::write(&path, body).map_err(|e| format!("tidak bisa menulis {}: {e}", path.display()))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(&path, fs::Permissions::from_mode(0o600));
    }
    Ok(path)
}

impl Record {
    pub fn new(root: &str, agent: &str, provider: &str, model: &str) -> Self {
        let started = now();
        Record {
            id: stamp(started),
            started,
            root: root.to_string(),
            agent: agent.to_string(),
            provider: provider.to_string(),
            model: model.trim().to_string(),
            notes: Vec::new(),
        }
    }

    pub fn save_in(&self, dir: &Path) -> Result<PathBuf, String> {
        let body =
            serde_json::to_string_pretty(self).map_err(|e| format!("gagal menyusun sesi: {e}"))?;
        write_secure(dir, &format!("{}.json", self.id), &format!("{body}\n"))
    }

    /// Laporan Markdown satu sesi: ringkasan pengaturan lalu percakapan berurutan.
    pub fn report(&self) -> String {
        let model = if self.model.trim().is_empty() {
            "(belum diisi)".to_string()
        } else {
            format!("{}/{}", self.provider, self.model)
        };
        let mut out = String::new();
        out.push_str(&format!(
            "# Laporan sesi Sweeper — {}\n\n",
            human(self.started)
        ));
        out.push_str(&format!("- Mulai: {}\n", human(self.started)));
        out.push_str(&format!("- Root proyek: `{}`\n", self.root));
        out.push_str(&format!("- Agen: {}\n", self.agent));
        out.push_str(&format!("- Model: {model}\n"));
        out.push_str(&format!("- Pesan: {}\n\n", self.notes.len()));
        out.push_str("## Percakapan\n\n");
        for note in &self.notes {
            out.push_str(&format!("### {}\n\n", note.who));
            let text = note.text.trim_end();
            if !text.is_empty() {
                out.push_str(text);
                out.push_str("\n\n");
            }
        }
        out
    }

    pub fn write_report_in(&self, dir: &Path) -> Result<PathBuf, String> {
        write_secure(dir, &format!("{}.md", self.id), &self.report())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(tag: &str) -> PathBuf {
        std::env::temp_dir().join(format!("sweeper-store-{}-{tag}", std::process::id()))
    }

    #[test]
    fn stamp_is_utc() {
        assert_eq!(stamp(0), "1970-01-01-000000");
        assert_eq!(stamp(1_767_225_600), "2026-01-01-000000");
        assert_eq!(human(1_767_225_600), "2026-01-01 00:00:00 UTC");
        assert_eq!(stamp(1_767_225_600 + 3_661), "2026-01-01-010101");
    }

    #[test]
    fn record_saves_json_and_markdown() {
        let dir = temp("record");
        let mut record = Record::new("/proyek", "Sweeper", "openrouter", "m:free");
        record.notes.push(Note {
            who: "kamu".into(),
            text: "halo".into(),
        });
        record.notes.push(Note {
            who: "sweeper".into(),
            text: "hai".into(),
        });
        let json = record.save_in(&dir.join("sessions")).unwrap();
        let text = fs::read_to_string(&json).unwrap();
        let back: Record = serde_json::from_str(&text).unwrap();
        assert_eq!(back, record);

        let md = record.write_report_in(&dir.join("reports")).unwrap();
        let report = fs::read_to_string(&md).unwrap();
        assert!(report.starts_with("# Laporan sesi Sweeper"));
        assert!(report.contains("- Agen: Sweeper"));
        assert!(report.contains("- Model: openrouter/m:free"));
        assert!(report.contains("### kamu"));
        assert!(report.contains("hai"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn empty_session_report_is_still_written() {
        let dir = temp("empty");
        let record = Record::new("/proyek", "Sweeper", "gemini", "");
        let md = record.write_report_in(&dir.join("reports")).unwrap();
        let report = fs::read_to_string(&md).unwrap();
        assert!(report.contains("- Pesan: 0"));
        assert!(report.contains("(belum diisi)"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn data_dir_ends_with_sweeper() {
        assert!(data_dir().ends_with("sweeper"));
    }
}
