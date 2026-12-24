// Biblioteca do Orla: favoritos, pastas, lista de leitura, histórico e ícones dos sites.
// Fica em <dados>/library.json, só no computador da pessoa. As senhas ficam em passwords.rs.

use base64::Engine as _;
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use tauri::{AppHandle, Manager};

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Bookmark {
    pub id: u64,
    pub title: String,
    pub url: String,
    /// Nome da pasta; vazio = barra de favoritos.
    pub folder: String,
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Visit {
    pub url: String,
    pub title: String,
    pub visits: u32,
    /// Última visita, em segundos desde 1970.
    pub last: i64,
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Library {
    pub version: u32,
    pub next_id: u64,
    pub imported_from: Option<String>,
    pub bookmarks: Vec<Bookmark>,
    pub folders: Vec<String>,
    pub reading: Vec<Visit>,
    pub history: Vec<Visit>,
    pub icons: HashMap<String, String>,
}

pub fn now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

/// Pasta de dados. Em testes, ORLA_DATA_DIR troca o lugar (só em versões de desenvolvimento).
pub fn data_dir(app: &AppHandle) -> PathBuf {
    if cfg!(debug_assertions) {
        if let Some(d) = std::env::var_os("ORLA_DATA_DIR") {
            return d.into();
        }
    }
    app.path().app_data_dir().unwrap_or_else(|_| std::env::temp_dir().join("orla"))
}

pub fn read<T: DeserializeOwned>(app: &AppHandle, name: &str) -> Option<T> {
    serde_json::from_slice(&std::fs::read(data_dir(app).join(name)).ok()?).ok()
}

/// Grava num arquivo ao lado e troca no fim: se o PC desligar no meio, nada se perde.
pub fn write<T: Serialize>(app: &AppHandle, name: &str, v: &T) -> Result<(), String> {
    let dir = data_dir(app);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let tmp = dir.join(format!("{name}.tmp"));
    std::fs::write(&tmp, serde_json::to_vec(v).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    std::fs::rename(tmp, dir.join(name)).map_err(|e| e.to_string())
}

pub fn host(url: &str) -> String {
    url::Url::parse(url)
        .ok()
        .and_then(|u| u.host_str().map(|h| h.trim_start_matches("www.").to_string()))
        .unwrap_or_default()
}

impl Library {
    pub fn load(app: &AppHandle) -> Self {
        let mut l: Library = read(app, "library.json").unwrap_or_default();
        l.repair();
        l
    }

    /// Completa dados de versões antigas.
    pub fn repair(&mut self) {
        for i in 0..self.bookmarks.len() {
            if self.bookmarks[i].id == 0 {
                self.bookmarks[i].id = self.new_id();
            }
            let f = self.bookmarks[i].folder.clone();
            self.add_folder(&f);
        }
    }

    fn new_id(&mut self) -> u64 {
        self.next_id = self.next_id.max(self.bookmarks.iter().map(|b| b.id).max().unwrap_or(0)) + 1;
        self.next_id
    }

    pub fn add_folder(&mut self, name: &str) {
        let name = name.trim();
        if !name.is_empty() && !self.folders.iter().any(|f| f == name) {
            self.folders.push(name.to_string());
        }
    }

    /// Cria (id = None) ou altera um favorito.
    pub fn save_bookmark(&mut self, id: Option<u64>, title: &str, url: &str, folder: &str) -> Result<u64, String> {
        let url = url.trim();
        let url = if url.contains("://") { url.to_string() } else { format!("https://{url}") };
        let u = url::Url::parse(&url).map_err(|_| "endereço inválido")?;
        if !matches!(u.scheme(), "http" | "https") {
            return Err("endereço inválido".into());
        }
        let title = match title.trim() {
            "" => host(u.as_str()),
            t => t.to_string(),
        };
        let folder = folder.trim().to_string();
        self.add_folder(&folder);
        match id.and_then(|id| self.bookmarks.iter_mut().find(|b| b.id == id)) {
            Some(b) => {
                (b.title, b.url, b.folder) = (title, u.to_string(), folder);
                Ok(b.id)
            }
            None => {
                let id = self.new_id();
                self.bookmarks.push(Bookmark { id, title, url: u.to_string(), folder });
                Ok(id)
            }
        }
    }

    /// Move para outra pasta e, se `before` existir, para antes daquele favorito.
    pub fn move_bookmark(&mut self, id: u64, folder: &str, before: Option<u64>) {
        if before == Some(id) {
            return;
        }
        let Some(i) = self.bookmarks.iter().position(|b| b.id == id) else { return };
        let mut b = self.bookmarks.remove(i);
        b.folder = folder.to_string();
        let to = before.and_then(|x| self.bookmarks.iter().position(|b| b.id == x)).unwrap_or(self.bookmarks.len());
        self.bookmarks.insert(to, b);
        self.add_folder(folder);
    }

    pub fn rename_folder(&mut self, from: &str, to: &str) {
        let to = to.trim();
        if to.is_empty() || from == to {
            return;
        }
        self.bookmarks.iter_mut().filter(|b| b.folder == from).for_each(|b| b.folder = to.to_string());
        if self.folders.iter().any(|f| f == to) {
            self.folders.retain(|f| f != from);
        } else if let Some(f) = self.folders.iter_mut().find(|f| *f == from) {
            *f = to.to_string();
        }
    }

    /// Apaga só a pasta: os favoritos dela voltam para a barra.
    pub fn delete_folder(&mut self, name: &str) {
        self.bookmarks.iter_mut().filter(|b| b.folder == name).for_each(|b| b.folder.clear());
        self.folders.retain(|f| f != name);
    }

    pub fn visit(&mut self, url: &str) {
        match self.history.iter_mut().find(|v| v.url == url) {
            Some(v) => {
                v.visits += 1;
                v.last = now();
            }
            None => self.history.push(Visit { url: url.into(), title: String::new(), visits: 1, last: now() }),
        }
        if self.history.len() > 20_000 {
            self.history.sort_by_key(|v| -v.last);
            self.history.truncate(15_000);
        }
    }

    pub fn icon(&self, url: &str) -> Option<&String> {
        self.icons.get(&host(url))
    }

    /// Junta o que veio de outro navegador sem apagar nem repetir o que já existe.
    fn merge(&mut self, bookmarks: Vec<Bookmark>, history: Vec<Visit>, icons: HashMap<String, String>) {
        for b in bookmarks {
            if !self.bookmarks.iter().any(|x| x.url == b.url) {
                let _ = self.save_bookmark(None, &b.title, &b.url, &b.folder);
            }
        }
        let mut at: HashMap<String, usize> = self.history.iter().enumerate().map(|(i, v)| (v.url.clone(), i)).collect();
        for v in history {
            if let Some(&i) = at.get(&v.url) {
                let mine = &mut self.history[i];
                mine.visits = mine.visits.max(v.visits);
                mine.last = mine.last.max(v.last);
                if mine.title.is_empty() {
                    mine.title = v.title;
                }
            } else {
                at.insert(v.url.clone(), self.history.len());
                self.history.push(v);
            }
        }
        for (h, i) in icons {
            self.icons.entry(h).or_insert(i);
        }
    }
}

// ---------- Importação do Brave ----------

fn brave_profile() -> Option<PathBuf> {
    let home = |v: &str| std::env::var_os(v).map(PathBuf::from);
    let base = if cfg!(windows) {
        home("LOCALAPPDATA")?.join("BraveSoftware/Brave-Browser/User Data")
    } else if cfg!(target_os = "macos") {
        home("HOME")?.join("Library/Application Support/BraveSoftware/Brave-Browser")
    } else {
        home("HOME")?.join(".config/BraveSoftware/Brave-Browser")
    };
    let p = base.join("Default");
    p.exists().then_some(p)
}

pub fn brave_available() -> bool {
    brave_profile().is_some()
}

fn walk(node: &serde_json::Value, folder: &str, out: &mut Vec<Bookmark>) {
    let name = node["name"].as_str().unwrap_or("");
    match (node["type"].as_str(), node["url"].as_str()) {
        (Some("url"), Some(url)) if url.starts_with("http") => {
            out.push(Bookmark { id: 0, title: name.into(), url: url.into(), folder: folder.into() })
        }
        (Some("folder"), _) => {
            let path = if folder.is_empty() { name.to_string() } else { format!("{folder} / {name}") };
            node["children"].as_array().into_iter().flatten().for_each(|c| walk(c, &path, out));
        }
        _ => {}
    }
}

fn brave_bookmarks(profile: &Path) -> Vec<Bookmark> {
    let mut out = vec![];
    let json: serde_json::Value = std::fs::read_to_string(profile.join("Bookmarks"))
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default();
    for (root, label) in [("bookmark_bar", ""), ("other", "Outros"), ("synced", "Celular")] {
        json["roots"][root]["children"].as_array().into_iter().flatten().for_each(|c| walk(c, label, &mut out));
    }
    out
}

/// O Brave mantém os bancos abertos: lemos uma cópia temporária e apagamos em seguida.
fn with_copy<T>(file: &Path, f: impl FnOnce(&rusqlite::Connection) -> rusqlite::Result<T>) -> Result<T, String> {
    let name = file.file_name().and_then(|n| n.to_str()).unwrap_or("db");
    let tmp = std::env::temp_dir().join(format!("orla-{}-{name}.db", std::process::id()));
    std::fs::copy(file, &tmp).map_err(|e| e.to_string())?;
    let r = rusqlite::Connection::open_with_flags(&tmp, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY).and_then(|db| f(&db));
    let _ = std::fs::remove_file(&tmp);
    r.map_err(|e| e.to_string())
}

fn brave_history(profile: &Path) -> Result<Vec<Visit>, String> {
    with_copy(&profile.join("History"), |db| {
        let mut st = db.prepare(
            "SELECT url, title, visit_count, last_visit_time FROM urls
             WHERE hidden = 0 AND url LIKE 'http%' ORDER BY visit_count DESC, last_visit_time DESC LIMIT 5000",
        )?;
        let rows = st.query_map([], |r| {
            Ok(Visit {
                url: r.get(0)?,
                title: r.get::<_, Option<String>>(1)?.unwrap_or_default(),
                visits: r.get::<_, i64>(2)?.max(0) as u32,
                // O Chromium conta microssegundos desde 1601.
                last: (r.get::<_, i64>(3)? / 1_000_000 - 11_644_473_600).max(0),
            })
        })?;
        Ok(rows.flatten().collect())
    })
}

fn brave_icons(profile: &Path, hosts: &std::collections::HashSet<String>) -> Result<HashMap<String, String>, String> {
    with_copy(&profile.join("Favicons"), |db| {
        let mut st = db.prepare(
            "SELECT m.page_url, b.image_data, b.width FROM icon_mapping m
             JOIN favicon_bitmaps b ON b.icon_id = m.icon_id WHERE b.image_data IS NOT NULL",
        )?;
        let mut best: HashMap<String, (i64, Vec<u8>)> = HashMap::new();
        let mut rows = st.query([])?;
        while let Some(r) = rows.next()? {
            let h = host(&r.get::<_, String>(0)?);
            let w: i64 = r.get(2)?;
            if hosts.contains(&h) && best.get(&h).is_none_or(|b| w > b.0) {
                best.insert(h, (w, r.get(1)?));
            }
        }
        let b64 = |b: Vec<u8>| format!("data:image/png;base64,{}", base64::engine::general_purpose::STANDARD.encode(b));
        Ok(best.into_iter().map(|(h, (_, b))| (h, b64(b))).collect())
    })
}

pub fn import_brave(lib: &mut Library) -> Result<(), String> {
    let p = brave_profile().ok_or("Brave não encontrado neste computador")?;
    let (bookmarks, history) = (brave_bookmarks(&p), brave_history(&p).unwrap_or_default());
    let hosts = bookmarks.iter().map(|b| host(&b.url)).chain(history.iter().take(400).map(|v| host(&v.url))).collect();
    let icons = brave_icons(&p, &hosts).unwrap_or_default();
    lib.merge(bookmarks, history, icons);
    lib.imported_from = Some("Brave".into());
    Ok(())
}

// ---------- Consultas ----------

/// Completa o que a pessoa está digitando com um site dos favoritos ou do histórico.
pub fn complete(lib: &Library, typed: &str) -> Option<String> {
    let q = typed.trim().to_lowercase();
    let q = q.trim_start_matches("https://").trim_start_matches("http://").trim_start_matches("www.");
    if q.len() < 2 || q.contains(' ') {
        return None;
    }
    let all = lib.bookmarks.iter().map(|b| (&b.url, u32::MAX)).chain(lib.history.iter().map(|v| (&v.url, v.visits)));
    let mut best: Option<(u32, String)> = None;
    for (url, score) in all {
        let full = url.split_once("://").map_or(url.as_str(), |(_, r)| r).trim_start_matches("www.").trim_end_matches('/');
        if !full.to_lowercase().starts_with(q) || best.as_ref().is_some_and(|(b, _)| score <= *b) {
            continue;
        }
        // Enquanto a pessoa ainda digita o domínio, completa só o domínio.
        let h = full.split(['/', '?', '#']).next().unwrap_or(full);
        best = Some((score, if h.to_lowercase().starts_with(q) { h.into() } else { full.into() }));
    }
    best.map(|(_, c)| c)
}

/// Mais visitados: um por site.
pub fn top_sites(lib: &Library, n: usize) -> Vec<Visit> {
    let mut by: HashMap<String, Visit> = HashMap::new();
    for v in &lib.history {
        let Ok(u) = url::Url::parse(&v.url) else { continue };
        let h = host(&v.url);
        if h.is_empty() {
            continue;
        }
        by.entry(h.clone())
            .or_insert_with(|| Visit { url: u.origin().ascii_serialization() + "/", title: h, ..Default::default() })
            .visits += v.visits;
    }
    let mut out: Vec<Visit> = by.into_values().collect();
    out.sort_by(|a, b| b.visits.cmp(&a.visits).then_with(|| a.title.cmp(&b.title)));
    out.truncate(n);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(url: &str, visits: u32) -> Visit {
        Visit { url: url.into(), visits, ..Default::default() }
    }

    fn lib() -> Library {
        let mut l = Library {
            history: vec![v("https://www.youtube.com/watch?v=1", 40), v("https://www.youtube.com/", 90), v("https://g1.globo.com/", 12)],
            ..Default::default()
        };
        l.save_bookmark(None, "GitHub", "github.com", "").unwrap();
        l
    }

    #[test]
    fn completa_endereco() {
        let l = lib();
        assert_eq!(complete(&l, "you").as_deref(), Some("youtube.com"));
        assert_eq!(complete(&l, "https://www.you").as_deref(), Some("youtube.com"));
        assert_eq!(complete(&l, "youtube.com/w").as_deref(), Some("youtube.com/watch?v=1"));
        assert_eq!(complete(&l, "git").as_deref(), Some("github.com"));
        assert_eq!(complete(&l, "como fazer"), None);
    }

    #[test]
    fn mais_visitados_um_por_site() {
        let t = top_sites(&lib(), 8);
        assert_eq!(t.len(), 2);
        assert_eq!((t[0].url.as_str(), t[0].visits), ("https://www.youtube.com/", 130));
    }

    #[test]
    fn organiza_favoritos() {
        let mut l = lib();
        let a = l.bookmarks[0].id;
        let b = l.save_bookmark(None, "", "https://a.com", "Estudo").unwrap();
        assert_eq!(l.bookmarks[1].title, "a.com");
        l.move_bookmark(b, "", Some(a));
        assert_eq!(l.bookmarks[0].id, b);
        l.move_bookmark(b, "Estudo", None);
        l.rename_folder("Estudo", "Escola");
        assert_eq!((l.bookmarks[1].folder.as_str(), l.folders.len()), ("Escola", 1));
        l.delete_folder("Escola");
        assert_eq!((l.bookmarks.len(), l.bookmarks[1].folder.as_str()), (2, ""));
        assert!(l.save_bookmark(None, "x", "javascript://x", "").is_err());
    }

    #[test]
    fn importar_de_novo_nao_repete() {
        let mut l = lib();
        let b = Bookmark { title: "Outro".into(), url: "https://github.com/".into(), ..Default::default() };
        l.merge(vec![b], vec![v("https://g1.globo.com/", 30)], HashMap::new());
        assert_eq!((l.bookmarks.len(), l.history.len(), l.history[2].visits), (1, 3, 30));
    }
}
