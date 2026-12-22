// Configurações do Orla, salvas em <dados>/settings.json.

use serde::{Deserialize, Serialize};

#[derive(Clone, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Settings {
    pub version: u32,
    /// google | duckduckgo | brave | startpage | bing
    pub search: String,
    pub block_trackers: bool,
    /// Sinal Global Privacy Control (Sec-GPC: 1).
    pub send_gpc: bool,
    /// Prevenção de rastreamento do WebView2 no nível "Estrita".
    pub strict_tracking: bool,
    /// light | dark | system
    pub theme: String,
    /// Endereço das novas abas. Vazio = página inicial do Orla.
    pub home: String,
    /// Reabrir as abas da última vez.
    pub restore: bool,
    /// waves | plain | photo
    pub background: String,
    /// Foto da conta Google, para o botão de perfil.
    pub photo: String,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            version: 0,
            search: "google".into(),
            block_trackers: true,
            send_gpc: true,
            strict_tracking: true,
            theme: "light".into(),
            home: String::new(),
            restore: true,
            background: "waves".into(),
            photo: String::new(),
        }
    }
}

pub const PHOTO_HOST: &str = "https://lh3.googleusercontent.com/";

impl Settings {
    /// Começo do endereço de busca; o termo vai no fim, já codificado.
    pub fn search_prefix(&self) -> &'static str {
        match self.search.as_str() {
            "brave" => "https://search.brave.com/search?q=",
            "startpage" => "https://www.startpage.com/do/search?q=",
            "bing" => "https://www.bing.com/search?q=",
            "duckduckgo" => "https://duckduckgo.com/?q=",
            _ => "https://www.google.com/search?q=",
        }
    }

    /// Garante valores válidos mesmo se o arquivo tiver sido editado à mão.
    pub fn sanitized(mut self) -> Self {
        let pick = |v: &mut String, ok: &[&str]| {
            if !ok.contains(&v.as_str()) {
                *v = ok[0].into();
            }
        };
        pick(&mut self.search, &["google", "duckduckgo", "brave", "startpage", "bing"]);
        pick(&mut self.theme, &["light", "dark", "system"]);
        pick(&mut self.background, &["waves", "plain", "photo"]);
        // Versões antigas seguiam o tema do sistema; o visual atual é claro por padrão.
        if self.version < 2 {
            self.version = 2;
            if self.theme == "system" {
                self.theme = "light".into();
            }
        }
        self.home = match url::Url::parse(self.home.trim()) {
            Ok(u) if matches!(u.scheme(), "http" | "https") => u.to_string(),
            _ => String::new(),
        };
        if !self.photo.starts_with(PHOTO_HOST) {
            self.photo.clear();
        }
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn corrige_valores_invalidos() {
        let s = Settings { search: "x".into(), theme: "neon".into(), home: "javascript:alert(1)".into(), photo: "https://x.com/a".into(), ..Default::default() }.sanitized();
        assert_eq!((s.search.as_str(), s.theme.as_str(), s.home.as_str(), s.photo.as_str()), ("google", "light", "", ""));
    }
}
