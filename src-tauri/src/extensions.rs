// Extensões: baixa da Chrome Web Store (ou usa uma pasta), confere o que ela pede
// e guarda em <dados>/extensions/<id>. Só instala depois da confirmação da pessoa.

use serde::{Deserialize, Serialize};
use std::io::{Cursor, Read};
use std::path::{Path, PathBuf};

const MAX_PACKAGE: u64 = 200 * 1024 * 1024;
const MAX_UNPACKED: u64 = 800 * 1024 * 1024;

#[derive(Clone, Serialize, Deserialize)]
pub struct Installed {
    pub id: String,
    pub name: String,
    pub version: String,
    /// Pasta dentro de <dados>/extensions, ou caminho de uma pasta da pessoa.
    pub dir: PathBuf,
    pub owned: bool,
    /// Página da extensão (popup ou opções), para abrir numa aba.
    pub page: Option<String>,
    #[serde(default = "yes")]
    pub enabled: bool,
}
fn yes() -> bool {
    true
}

#[derive(Clone, Serialize)]
pub struct Pending {
    pub name: String,
    pub version: String,
    pub asks: Vec<String>,
    pub dir: PathBuf,
    pub owned: bool,
    #[serde(skip)]
    pub page: Option<String>,
}

/// Aceita o link da loja ou só o código da extensão (32 letras de "a" a "p").
pub fn store_id(input: &str) -> Option<String> {
    input
        .split(|c: char| !c.is_ascii_alphanumeric())
        .find(|p| p.len() == 32 && p.bytes().all(|b| (b'a'..=b'p').contains(&b)))
        .map(str::to_string)
}

fn agent() -> ureq::Agent {
    use ureq::tls::{RootCerts, TlsConfig, TlsProvider};
    let tls = TlsConfig::builder().provider(TlsProvider::NativeTls).root_certs(RootCerts::PlatformVerifier).build();
    ureq::Agent::config_builder().tls_config(tls).timeout_global(Some(std::time::Duration::from_secs(180))).build().into()
}

pub fn download(id: &str) -> Result<Vec<u8>, String> {
    let url = format!(
        "https://clients2.google.com/service/update2/crx?response=redirect&prodversion=140.0.0.0&acceptformat=crx2,crx3&x=id%3D{id}%26uc"
    );
    let mut res = agent().get(&url).call().map_err(|e| format!("não consegui baixar da loja: {e}"))?;
    let bytes = res
        .body_mut()
        .with_config()
        .limit(MAX_PACKAGE)
        .read_to_vec()
        .map_err(|e| format!("não consegui baixar da loja: {e}"))?;
    if bytes.is_empty() {
        return Err("a loja não entregou essa extensão".into());
    }
    Ok(bytes)
}

/// Um .crx é um .zip com um cabeçalho na frente.
fn zip_part(b: &[u8]) -> Result<&[u8], String> {
    let bad = || "arquivo de extensão inválido".to_string();
    if b.starts_with(b"PK") {
        return Ok(b);
    }
    if b.len() < 16 || !b.starts_with(b"Cr24") {
        return Err(bad());
    }
    let n = |i: usize| u32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]]) as usize;
    let start = match n(4) {
        2 => 16usize.checked_add(n(8)).and_then(|x| x.checked_add(n(12))),
        3 => 12usize.checked_add(n(8)),
        _ => None,
    };
    start.and_then(|s| b.get(s..)).ok_or_else(bad)
}

pub fn unpack(package: &[u8], dir: &Path) -> Result<(), String> {
    let err = |e: &dyn std::fmt::Display| format!("não consegui abrir a extensão: {e}");
    let mut zip = zip::ZipArchive::new(Cursor::new(zip_part(package)?)).map_err(|e| err(&e))?;
    let _ = std::fs::remove_dir_all(dir);
    let mut left = MAX_UNPACKED;
    for i in 0..zip.len() {
        let mut f = zip.by_index(i).map_err(|e| err(&e))?;
        // enclosed_name recusa caminhos que tentam sair da pasta.
        let Some(rel) = f.enclosed_name() else { continue };
        if rel.starts_with("_metadata") {
            continue;
        }
        let to = dir.join(rel);
        if f.is_dir() {
            std::fs::create_dir_all(&to).map_err(|e| err(&e))?;
            continue;
        }
        if let Some(p) = to.parent() {
            std::fs::create_dir_all(p).map_err(|e| err(&e))?;
        }
        let mut out = std::fs::File::create(&to).map_err(|e| err(&e))?;
        let n = std::io::copy(&mut f.by_ref().take(left + 1), &mut out).map_err(|e| err(&e))?;
        if n > left {
            return Err("a extensão é grande demais".into());
        }
        left -= n;
    }
    Ok(())
}

pub fn inspect(dir: &Path, owned: bool) -> Result<Pending, String> {
    let raw = std::fs::read_to_string(dir.join("manifest.json")).map_err(|_| "essa pasta não tem uma extensão (falta o manifest.json)")?;
    let m: serde_json::Value = serde_json::from_str(raw.trim_start_matches('\u{feff}')).map_err(|_| "manifest.json inválido")?;

    let mut name = m["name"].as_str().unwrap_or("Extensão").to_string();
    if let Some(key) = name.strip_prefix("__MSG_").and_then(|k| k.strip_suffix("__")) {
        let langs = ["pt_BR", "pt", m["default_locale"].as_str().unwrap_or("en"), "en"];
        let found = langs.iter().find_map(|l| {
            let t = std::fs::read_to_string(dir.join("_locales").join(l).join("messages.json")).ok()?;
            let j: serde_json::Value = serde_json::from_str(t.trim_start_matches('\u{feff}')).ok()?;
            j.as_object()?.iter().find(|(k, _)| k.eq_ignore_ascii_case(key))?.1["message"].as_str().map(str::to_string)
        });
        name = found.unwrap_or_else(|| "Extensão".into());
    }

    let list = |k: &str| m[k].as_array().into_iter().flatten().filter_map(|v| v.as_str().map(str::to_string)).collect::<Vec<_>>();
    let perms = [list("permissions"), list("host_permissions")].concat();
    let mut sites: Vec<String> = perms.iter().filter(|p| p.contains("://") || *p == "<all_urls>").cloned().collect();
    for c in m["content_scripts"].as_array().into_iter().flatten() {
        sites.extend(c["matches"].as_array().into_iter().flatten().filter_map(|v| v.as_str().map(str::to_string)));
    }
    let all = |s: &String| s == "<all_urls>" || s.starts_with("*://*/") || s.starts_with("http://*/") || s.starts_with("https://*/");
    let mut asks = vec![];
    if sites.iter().any(all) {
        asks.push("Ler e alterar o que você vê em todos os sites".to_string());
    } else if !sites.is_empty() {
        sites.sort();
        sites.dedup();
        let more = if sites.len() > 3 { format!(" e mais {}", sites.len() - 3) } else { String::new() };
        asks.push(format!("Ler e alterar dados em {}{more}", sites.iter().take(3).cloned().collect::<Vec<_>>().join(", ")));
    }
    for (p, t) in [
        ("history", "Ver seu histórico"),
        ("tabs", "Ver os sites abertos"),
        ("cookies", "Usar os cookies dos sites"),
        ("downloads", "Controlar downloads"),
        ("clipboardRead", "Ler o que você copiou"),
        ("nativeMessaging", "Conversar com programas do computador"),
        ("proxy", "Mudar sua conexão"),
        ("webRequest", "Ver os pedidos de rede das páginas"),
    ] {
        if perms.iter().any(|x| x == p) {
            asks.push(t.to_string());
        }
    }

    let page = ["action", "browser_action", "page_action"]
        .iter()
        .find_map(|k| m[*k]["default_popup"].as_str())
        .or(m["options_ui"]["page"].as_str())
        .or(m["options_page"].as_str())
        .map(|s| s.trim_start_matches('/').to_string());

    Ok(Pending { name, version: m["version"].as_str().unwrap_or("").into(), asks, dir: dir.into(), owned, page })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    #[ignore = "precisa de internet"]
    fn conexao_segura() {
        assert_eq!(agent().get("https://example.com/").call().unwrap().status(), 200);
        assert!(agent().get("https://expired.badssl.com/").call().is_err());
    }

    #[test]
    fn acha_o_codigo_no_link() {
        let id = "abcdefghijklmnopabcdefghijklmnop";
        assert_eq!(store_id(&format!("https://chromewebstore.google.com/detail/nome-dela/{id}?hl=pt")).as_deref(), Some(id));
        assert_eq!(store_id(id).as_deref(), Some(id));
        assert_eq!(store_id("https://example.com/"), None);
    }

    #[test]
    fn abre_crx3_e_le_o_que_pede() {
        let mut zip = zip::ZipWriter::new(Cursor::new(vec![]));
        let o = zip::write::SimpleFileOptions::default();
        zip.start_file("manifest.json", o).unwrap();
        zip.write_all(br#"{"name":"__MSG_n__","version":"1.2","default_locale":"en","permissions":["cookies"],"host_permissions":["<all_urls>"],"action":{"default_popup":"p.html"}}"#).unwrap();
        zip.start_file("_locales/en/messages.json", o).unwrap();
        zip.write_all(br#"{"N":{"message":"Teste"}}"#).unwrap();
        zip.start_file("_metadata/x.json", o).unwrap();
        zip.write_all(b"{}").unwrap();
        zip.start_file("../fora.txt", o).unwrap();
        zip.write_all(b"x").unwrap();
        let body = zip.finish().unwrap().into_inner();
        let mut crx = b"Cr24".to_vec();
        crx.extend(3u32.to_le_bytes());
        crx.extend(5u32.to_le_bytes());
        crx.extend(b"hello");
        crx.extend(body);

        let root = std::env::temp_dir().join(format!("orla-ext-{}", std::process::id()));
        let dir = root.join("e");
        unpack(&crx, &dir).unwrap();
        assert!(!dir.join("_metadata").exists());
        assert!(!root.join("fora.txt").exists());
        let p = inspect(&dir, true).unwrap();
        assert_eq!((p.name.as_str(), p.version.as_str(), p.page.as_deref()), ("Teste", "1.2", Some("p.html")));
        assert_eq!(p.asks.len(), 2);
        assert!(unpack(b"lixo", &dir).is_err());
        assert!(unpack(b"Cr24\x03\0\0\0\xff\xff\xff\xff0000000", &dir).is_err());
        let _ = std::fs::remove_dir_all(root);
    }
}
