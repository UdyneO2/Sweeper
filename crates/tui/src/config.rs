//! Konfigurasi Mode Code di `~/.config/sweeper/config.json` dengan izin 0600.
//!
//! API key bisa ditimpa lewat env `SWEEPER_GEMINI_KEY`, `SWEEPER_OPENROUTER_KEY`,
//! dan `SWEEPER_NINEROUTER_KEY` supaya tidak perlu disimpan di berkas.

use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use sweeper_core::model::{Provider, Settings};

/// Provider cadangan untuk auto-switch (selain provider utama).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Extra {
    pub api_key: String,
    pub model: String,
    /// Kosong berarti bawaan provider.
    pub base_url: String,
}

fn yes() -> bool {
    true
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub provider: Provider,
    pub api_key: String,
    pub model: String,
    /// Kosong berarti bawaan provider.
    pub base_url: String,
    /// Daftar model cadangan yang sudah pernah diambil (provider aktif).
    pub models: Vec<String>,
    /// Cache daftar model per provider (id provider -> daftar model), supaya pengambilan
    /// bisa ditunda (deferred) dan tidak perlu diulang tiap ganti provider.
    #[serde(default)]
    pub models_cache: std::collections::BTreeMap<String, Vec<String>>,
    /// Mode offline/air-gapped: tidak melakukan panggilan jaringan; pakai cache.
    #[serde(default)]
    pub offline: bool,
    /// Cache prompt terakhir (untuk mode offline/air-gapped).
    #[serde(default)]
    pub prompt_cache: String,
    /// Pindah otomatis ke provider/model lain saat kuota habis atau error.
    #[serde(default = "yes")]
    pub auto_switch: bool,
    /// Provider cadangan (id provider -> key dan model). Env `SWEEPER_<ID>_KEY` juga dipakai.
    #[serde(default)]
    pub providers: std::collections::BTreeMap<String, Extra>,
    /// Urutan failover; yang tidak tercantum mengikuti urutan bawaan.
    #[serde(default)]
    pub chain: Vec<Provider>,
    /// Folder proyek; kosong berarti folder kerja saat ini.
    pub root: String,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            provider: Provider::NineRouter,
            api_key: String::new(),
            model: String::new(),
            base_url: String::new(),
            models: vec![],
            models_cache: std::collections::BTreeMap::new(),
            offline: false,
            prompt_cache: String::new(),
            auto_switch: true,
            providers: std::collections::BTreeMap::new(),
            chain: vec![],
            root: String::new(),
        }
    }
}

fn home() -> PathBuf {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."))
}

/// Nama env yang menimpa API key provider.
pub fn key_env(provider: Provider) -> &'static str {
    match provider {
        Provider::Gemini => "SWEEPER_GEMINI_KEY",
        Provider::OpenRouter => "SWEEPER_OPENROUTER_KEY",
        Provider::NineRouter => "SWEEPER_NINEROUTER_KEY",
        Provider::Ollama => "SWEEPER_OLLAMA_KEY",
        Provider::LmStudio => "SWEEPER_LMSTUDIO_KEY",
        Provider::LocalAI => "SWEEPER_LOCALAI_KEY",
        Provider::Jan => "SWEEPER_JAN_KEY",
        Provider::Custom => "SWEEPER_CUSTOM_KEY",
        Provider::Groq => "SWEEPER_GROQ_KEY",
        Provider::Cerebras => "SWEEPER_CEREBRAS_KEY",
        Provider::Mistral => "SWEEPER_MISTRAL_KEY",
        Provider::SambaNova => "SWEEPER_SAMBANOVA_KEY",
        Provider::Nvidia => "SWEEPER_NVIDIA_KEY",
        Provider::GithubModels => "SWEEPER_GITHUB_KEY",
        Provider::Cloudflare => "SWEEPER_CLOUDFLARE_KEY",
        Provider::HuggingFace => "SWEEPER_HUGGINGFACE_KEY",
        Provider::Pollinations => "SWEEPER_POLLINATIONS_KEY",
    }
}

/// `~/.config/sweeper/config.json`, menghormati `XDG_CONFIG_HOME`.
pub fn config_path() -> PathBuf {
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .unwrap_or_else(|| home().join(".config"));
    base.join("sweeper").join("config.json")
}

impl Config {
    pub fn load() -> Result<Config, String> {
        let path = config_path();
        if !path.exists() {
            return Ok(Config::default());
        }
        let text = fs::read_to_string(&path)
            .map_err(|e| format!("tidak bisa membaca {}: {e}", path.display()))?;
        serde_json::from_str(&text).map_err(|e| format!("{} tidak valid: {e}", path.display()))
    }

    /// Menulis berkas beserta foldernya; mode 0600 di Unix karena berisi API key.
    pub fn save(&self) -> Result<PathBuf, String> {
        self.save_to(&config_path())
    }

    /// Menulis ke path tertentu; dipakai tes dan panel setelan TUI.
    pub fn save_to(&self, path: &Path) -> Result<PathBuf, String> {
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir)
                .map_err(|e| format!("tidak bisa membuat {}: {e}", dir.display()))?;
        }
        let text = serde_json::to_string_pretty(self)
            .map_err(|e| format!("gagal menyusun config: {e}"))?;
        fs::write(path, format!("{text}\n"))
            .map_err(|e| format!("tidak bisa menulis {}: {e}", path.display()))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::Permissions::from_mode(0o600);
            fs::set_permissions(path, mode)
                .map_err(|e| format!("tidak bisa mengatur izin {}: {e}", path.display()))?;
        }
        Ok(path.to_path_buf())
    }

    /// API key efektif: env menang atas berkas.
    pub fn api_key(&self) -> String {
        match std::env::var(key_env(self.provider)) {
            Ok(v) if !v.trim().is_empty() => v.trim().to_string(),
            _ => self.api_key.trim().to_string(),
        }
    }

    pub fn base_url(&self) -> String {
        if self.base_url.trim().is_empty() {
            self.provider.default_base().to_string()
        } else {
            self.base_url.trim().to_string()
        }
    }

    /// Pengaturan inti untuk failover: provider utama, provider cadangan, dan key dari env.
    pub fn to_settings(&self) -> Settings {
        let mut s = Settings::default();
        s.provider = self.provider;
        s.auto_switch = self.auto_switch;
        if !self.chain.is_empty() {
            s.chain = self.chain.clone();
        }
        for (id, extra) in &self.providers {
            if let Some(p) = Provider::from_id(id) {
                let c = s.config_mut(p);
                c.api_key = extra.api_key.trim().to_string();
                c.model = extra.model.trim().to_string();
                c.base_url = extra.base_url.trim().to_string();
            }
        }
        for p in Provider::ALL {
            if let Ok(v) = std::env::var(key_env(p)) {
                if !v.trim().is_empty() {
                    s.config_mut(p).api_key = v.trim().to_string();
                }
            }
            if let Some(list) = self.models_cache.get(p.id()) {
                s.config_mut(p).models = list.clone();
            }
        }
        let main = s.config_mut(self.provider);
        main.api_key = self.api_key();
        main.model = self.model.trim().to_string();
        main.base_url = self.base_url.trim().to_string();
        if !self.models.is_empty() {
            main.models = self.models.clone();
        }
        s
    }

    /// Model utama diikuti cadangan, sama seperti fallback di aplikasi.
    /// Jika daftar aktif kosong, pakai cache provider yang sesuai (pengambilan tertunda).
    pub fn models(&self) -> Vec<String> {
        if self.model.trim().is_empty() {
            return vec![];
        }
        let cached = self
            .models_cache
            .get(self.provider.id())
            .cloned()
            .unwrap_or_default();
        let list = if self.models.is_empty() { cached } else { self.models.clone() };
        sweeper_core::ai::model_candidates(self.model.trim(), &list, true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_config_has_no_secret() {
        let c = Config::default();
        assert!(c.api_key.is_empty());
        assert_eq!(c.provider, Provider::NineRouter);
    }

    #[test]
    fn empty_base_url_falls_back_to_provider_default() {
        let mut c = Config::default();
        assert_eq!(c.base_url(), Provider::NineRouter.default_base());
        c.base_url = "http://localhost:20128/v1".into();
        assert_eq!(c.base_url(), "http://localhost:20128/v1");
    }

    #[test]
    fn models_include_primary_first() {
        let mut c = Config::default();
        assert!(c.models().is_empty());
        c.model = "utama".into();
        c.models = vec!["utama".into(), "cadangan".into()];
        assert_eq!(
            c.models(),
            vec!["utama".to_string(), "cadangan".to_string()]
        );
    }

    #[test]
    fn settings_merge_main_extras_and_env() {
        let mut c = Config::default();
        c.provider = Provider::Groq;
        c.api_key = "gk".into();
        c.model = "llama-x".into();
        c.providers.insert(
            "cerebras".into(),
            Extra { api_key: "ck".into(), model: "gpt-oss-120b".into(), base_url: String::new() },
        );
        let s = c.to_settings();
        assert_eq!(s.provider, Provider::Groq);
        assert_eq!(s.model(Provider::Groq), "llama-x");
        assert_eq!(s.api_key(Provider::Cerebras), "ck");
        assert!(s.is_ready(Provider::Cerebras));
        assert!(s.auto_switch);
        let chain = sweeper_core::failover::build_chain(&s, Some((Provider::Groq, "llama-x".into())));
        assert!(chain.iter().any(|l| l.provider == Provider::Cerebras));
    }

    #[test]
    fn old_config_without_new_fields_still_loads() {
        let c: Config = serde_json::from_str(r#"{"provider":"gemini","model":"m"}"#).unwrap();
        assert!(c.auto_switch);
        assert!(c.providers.is_empty());
    }

    #[test]
    fn config_path_ends_with_sweeper_config_json() {
        let p = config_path();
        assert!(p.ends_with("sweeper/config.json"));
    }
}
