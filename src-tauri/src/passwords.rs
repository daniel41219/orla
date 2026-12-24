// Senhas importadas de outro navegador (arquivo CSV).
//
// Ficam em <dados>/senhas.bin, cifradas pelo Windows (DPAPI) com a conta da pessoa: copiado
// para outro PC ou outra conta, o arquivo não abre. Na memória fica só o índice (site e usuário);
// a senha é decifrada na hora de usar. Nada é preenchido sozinho: a pessoa escolhe a conta, e o
// site precisa ser o mesmo em que a senha foi salva.

use crate::library;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Mutex;
use tauri::{AppHandle, Emitter, Webview};
use url::Url;

const FILE: &str = "senhas.bin";

#[derive(Clone, Serialize, Deserialize)]
struct Login {
    id: u32,
    /// Endereço sem caminho: https://site.com
    site: String,
    user: String,
    pass: String,
}

/// O que a interface pode ver: nunca a senha.
#[derive(Clone, Serialize)]
pub struct Entry {
    pub id: u32,
    pub site: String,
    pub user: String,
}

#[derive(Serialize)]
pub struct Imported {
    added: usize,
    skipped: usize,
    file: String,
}

static INDEX: Mutex<Vec<Entry>> = Mutex::new(vec![]);
/// Uma gravação por vez.
static WRITING: Mutex<()> = Mutex::new(());
/// Arquivo que acabou de ser importado, para a pessoa poder apagar.
static SOURCE: Mutex<Option<PathBuf>> = Mutex::new(None);

fn hold<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

fn load(app: &AppHandle) -> Result<Vec<Login>, String> {
    let f = library::data_dir(app).join(FILE);
    if !f.exists() {
        return Ok(vec![]);
    }
    let plain = seal::open(&std::fs::read(f).map_err(|e| e.to_string())?)?;
    serde_json::from_slice(&plain).map_err(|_| "O arquivo de senhas do Orla está danificado.".into())
}

fn save(app: &AppHandle, all: &[Login]) -> Result<(), String> {
    let dir = library::data_dir(app);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let sealed = seal::close(&serde_json::to_vec(all).map_err(|e| e.to_string())?)?;
    let tmp = dir.join("senhas.tmp");
    std::fs::write(&tmp, sealed).map_err(|e| e.to_string())?;
    std::fs::rename(tmp, dir.join(FILE)).map_err(|e| e.to_string())?;
    index(all);
    Ok(())
}

fn index(all: &[Login]) {
    *hold(&INDEX) = all.iter().map(|l| Entry { id: l.id, site: l.site.clone(), user: l.user.clone() }).collect();
}

pub fn init(app: &AppHandle) {
    match load(app) {
        Ok(all) => index(&all),
        Err(e) => eprintln!("Orla: senhas: {e}"),
    }
}

pub fn list() -> Vec<Entry> {
    hold(&INDEX).clone()
}

/// Contas salvas para a página aberta.
pub fn for_page(url: &str) -> Vec<Entry> {
    let Some(u) = Url::parse(url).ok().filter(|u| u.scheme().starts_with("http")) else { return vec![] };
    hold(&INDEX).iter().filter(|e| fits(&e.site, &u)).cloned().collect()
}

/// A senha de `site` pode ser usada em `page`? Mesmo endereço, ou um dentro do outro
/// (site.com e login.site.com). Senha de site seguro nunca vai para página sem segurança.
fn fits(site: &str, page: &Url) -> bool {
    let Ok(s) = Url::parse(site) else { return false };
    if page.scheme() != "https" && s.scheme() == "https" {
        return false;
    }
    let (Some(a), Some(b)) = (s.host_str(), page.host_str()) else { return false };
    let (a, b) = (a.trim_start_matches("www."), b.trim_start_matches("www."));
    let inside = |x: &str, y: &str| x.strip_suffix(y).is_some_and(|r| r.ends_with('.')) && y.contains('.') && s.domain().is_some();
    s.port() == page.port() && (a == b || inside(a, b) || inside(b, a))
}

// ---------- Importação ----------

/// CSV com aspas, vírgulas e quebras de linha dentro dos campos.
fn csv(text: &str) -> Vec<Vec<String>> {
    let (mut rows, mut row, mut cell, mut quoted) = (vec![], vec![], String::new(), false);
    let mut it = text.trim_start_matches('\u{feff}').chars().peekable();
    while let Some(c) = it.next() {
        match c {
            '"' if quoted && it.peek() == Some(&'"') => {
                it.next();
                cell.push('"');
            }
            '"' if quoted => quoted = false,
            '"' if cell.is_empty() => quoted = true,
            ',' if !quoted => row.push(std::mem::take(&mut cell)),
            '\r' if !quoted && it.peek() == Some(&'\n') => {}
            '\n' if !quoted => {
                row.push(std::mem::take(&mut cell));
                rows.push(std::mem::take(&mut row));
            }
            c => cell.push(c),
        }
    }
    if !cell.is_empty() || !row.is_empty() {
        row.push(cell);
        rows.push(row);
    }
    rows
}

/// Junta o arquivo ao que já existe. A mesma conta no mesmo site fica com a senha do arquivo.
fn merge(all: &mut Vec<Login>, text: &str) -> Result<(usize, usize), String> {
    let rows = csv(text);
    let head: Vec<String> = rows.first().into_iter().flatten().map(|h| h.trim().to_lowercase()).collect();
    let col = |names: &[&str]| head.iter().position(|h| names.contains(&h.as_str()));
    let (Some(url), Some(user), Some(pass)) = (col(&["url", "login_uri", "website"]), col(&["username", "login_username"]), col(&["password", "login_password"])) else {
        return Err("Esse arquivo não parece ser de senhas. Use o CSV exportado pelo Brave, Chrome ou Edge.".into());
    };
    let mut at: HashMap<(String, String), usize> = all.iter().enumerate().map(|(i, l)| ((l.site.clone(), l.user.clone()), i)).collect();
    let mut next = all.iter().map(|l| l.id).max().unwrap_or(0);
    let (mut added, mut skipped) = (0, 0);
    for r in rows.iter().skip(1).filter(|r| r.iter().any(|c| !c.is_empty())) {
        let get = |i: usize| r.get(i).cloned().unwrap_or_default();
        let site = Url::parse(get(url).trim()).ok().filter(|u| matches!(u.scheme(), "http" | "https")).map(|u| u.origin().ascii_serialization());
        let (Some(site), user, pass) = (site, get(user), get(pass)) else {
            skipped += 1; // apps de celular e endereços inválidos
            continue;
        };
        if pass.is_empty() {
            skipped += 1;
            continue;
        }
        added += 1;
        match at.get(&(site.clone(), user.clone())) {
            Some(&i) => all[i].pass = pass,
            None => {
                next += 1;
                at.insert((site.clone(), user.clone()), all.len());
                all.push(Login { id: next, site, user, pass });
            }
        }
    }
    Ok((added, skipped))
}

pub fn import(app: &AppHandle, file: PathBuf) -> Result<Imported, String> {
    if std::fs::metadata(&file).map_err(|e| e.to_string())?.len() > 20 * 1024 * 1024 {
        return Err("Esse arquivo é grande demais para ser de senhas.".into());
    }
    let text = String::from_utf8(std::fs::read(&file).map_err(|e| e.to_string())?).map_err(|_| "Não consegui ler esse arquivo.")?;
    let _one = hold(&WRITING);
    let mut all = load(app)?;
    let (added, skipped) = merge(&mut all, &text)?;
    save(app, &all)?;
    let name = file.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    *hold(&SOURCE) = Some(file);
    Ok(Imported { added, skipped, file: name })
}

/// Apaga do PC o arquivo que acabou de ser importado.
pub fn delete_source() -> Result<(), String> {
    let f = hold(&SOURCE).take().ok_or("Nenhum arquivo para apagar.")?;
    std::fs::remove_file(f).map_err(|e| format!("Não consegui apagar o arquivo: {e}"))
}

/// Remove uma conta, ou todas (None).
pub fn delete(app: &AppHandle, id: Option<u32>) -> Result<(), String> {
    let _one = hold(&WRITING);
    let mut all = if id.is_some() { load(app)? } else { vec![] };
    all.retain(|l| Some(l.id) != id);
    save(app, &all)
}

/// Copia a senha sem deixá-la no histórico da área de transferência do Windows.
pub fn copy(app: &AppHandle, id: u32) -> Result<(), String> {
    let l = load(app)?.into_iter().find(|l| l.id == id).ok_or("Essa senha não existe mais.")?;
    seal::copy(&l.pass)
}

// ---------- Preencher ----------

/// Roda na página. Em modo estrito a página não consegue ler o código que a preenche, e
/// `location` não pode ser falsificado: se a página mudou no meio do caminho, nada é escrito.
const FILL: &str = r#"(() => { "use strict";
  if (location.origin !== ORIGIN) return "moved";
  const all = [];
  const walk = (root) => { for (const e of root.querySelectorAll("*")) { if (e.shadowRoot) walk(e.shadowRoot); if (e instanceof HTMLInputElement) all.push(e); } };
  walk(document);
  const seen = (e) => { const r = e.getBoundingClientRect(); return r.width > 8 && r.height > 8 && getComputedStyle(e).visibility !== "hidden" && !e.disabled && !e.readOnly; };
  const list = all.filter(seen);
  const pass = list.find((e) => e.type === "password" && e.autocomplete !== "new-password");
  const texts = list.filter((e) => /^(text|email|tel)$/.test(e.type) && !/search|busca|one-time/i.test(`${e.name} ${e.id} ${e.autocomplete} ${e.getAttribute("role")}`));
  const hint = (e) => /user|email|e-mail|login|cpf|usu[aá]rio|identifier|account|matr[ií]cula/i.test(`${e.autocomplete} ${e.name} ${e.id} ${e.type} ${e.placeholder}`);
  const user = pass ? texts.filter((e) => e.form === pass.form && list.indexOf(e) < list.indexOf(pass)).pop() : texts.find((e) => e.autocomplete.includes("username")) ?? texts.find(hint);
  const set = (e, v) => {
    e.focus();
    Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value").set.call(e, v);
    e.dispatchEvent(new InputEvent("input", { bubbles: true, composed: true })); e.dispatchEvent(new Event("change", { bubbles: true }));
  };
  if (user && USER) set(user, USER);
  if (pass) set(pass, PASS);
  return pass ? "ok" : user && USER ? "user" : "none";
})()"#;

pub fn fill(app: &AppHandle, wv: &Webview, id: u32) -> Result<(), String> {
    let page = wv.url().map_err(|e| e.to_string())?;
    let l = load(app)?.into_iter().find(|l| l.id == id && fits(&l.site, &page)).ok_or("Essa senha é de outro site.")?;
    let js = |s: &str| serde_json::to_string(s).unwrap_or_default();
    // Troca só os marcadores do código; os valores entram por último, uma vez cada.
    let code = format!(
        "((ORIGIN, USER, PASS) => {{ \"use strict\"; return {FILL}; }})({}, {}, {})",
        js(&page.origin().ascii_serialization()),
        js(&l.user),
        js(&l.pass)
    );
    let _ = wv.set_focus();
    let app = app.clone();
    wv.eval_with_callback(code, move |r| {
        let said = match serde_json::from_str::<String>(&r).unwrap_or_default().as_str() {
            "ok" => return,
            "user" => "Usuário preenchido. Avance e clique na chave de novo para a senha.",
            "none" => "Abra a tela de login deste site e clique na chave de novo.",
            _ => "Não consegui preencher nesta página.",
        };
        let _ = app.emit_to("ui", "toast", said);
    })
    .map_err(|e| e.to_string())
}

#[cfg(windows)]
mod seal {
    use windows::core::{w, PCWSTR};
    use windows::Win32::Foundation::{GlobalFree, LocalFree, HANDLE, HLOCAL};
    use windows::Win32::Security::Cryptography::*;
    use windows::Win32::System::DataExchange::*;
    use windows::Win32::System::Memory::*;

    const SALT: &[u8] = b"orla-senhas-1";

    fn blob(b: &[u8]) -> CRYPT_INTEGER_BLOB {
        CRYPT_INTEGER_BLOB { cbData: b.len() as u32, pbData: b.as_ptr() as *mut u8 }
    }

    unsafe fn take(out: CRYPT_INTEGER_BLOB) -> Vec<u8> {
        let v = std::slice::from_raw_parts(out.pbData, out.cbData as usize).to_vec();
        std::ptr::write_bytes(out.pbData, 0, out.cbData as usize);
        LocalFree(Some(HLOCAL(out.pbData as _)));
        v
    }

    pub fn close(plain: &[u8]) -> Result<Vec<u8>, String> {
        let mut out = CRYPT_INTEGER_BLOB::default();
        unsafe {
            CryptProtectData(&blob(plain), PCWSTR::null(), Some(&blob(SALT)), None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut out)
                .map_err(|e| format!("O Windows não conseguiu proteger as senhas: {}", e.message()))?;
            Ok(take(out))
        }
    }

    pub fn open(sealed: &[u8]) -> Result<Vec<u8>, String> {
        let mut out = CRYPT_INTEGER_BLOB::default();
        unsafe {
            CryptUnprotectData(&blob(sealed), None, Some(&blob(SALT)), None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut out)
                .map_err(|_| "Estas senhas só abrem na conta do Windows em que foram importadas.".to_string())?;
            Ok(take(out))
        }
    }

    unsafe fn put(format: u32, bytes: &[u8]) -> windows::core::Result<()> {
        let mem = GlobalAlloc(GMEM_MOVEABLE, bytes.len())?;
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), GlobalLock(mem) as *mut u8, bytes.len());
        let _ = GlobalUnlock(mem);
        if let Err(e) = SetClipboardData(format, Some(HANDLE(mem.0))) {
            let _ = GlobalFree(Some(mem));
            return Err(e);
        }
        Ok(())
    }

    pub fn copy(text: &str) -> Result<(), String> {
        let wide: Vec<u8> = text.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect();
        unsafe {
            OpenClipboard(None).map_err(|e| e.message())?;
            // O aviso para não guardar vem antes do texto.
            let r = EmptyClipboard()
                .and_then(|_| put(RegisterClipboardFormatW(w!("ExcludeClipboardContentFromMonitorProcessing")), &[0; 4]))
                .and_then(|_| put(13, &wide)); // CF_UNICODETEXT
            let _ = CloseClipboard();
            r.map_err(|e| e.message())
        }
    }
}

#[cfg(not(windows))]
mod seal {
    const NO: &str = "ainda não disponível neste sistema";
    pub fn close(_: &[u8]) -> Result<Vec<u8>, String> {
        Err(NO.into())
    }
    pub fn open(_: &[u8]) -> Result<Vec<u8>, String> {
        Err(NO.into())
    }
    pub fn copy(_: &str) -> Result<(), String> {
        Err(NO.into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn le_csv_dificil() {
        let r = csv("\u{feff}name,url,username,password,note\r\nA,https://a.com/x,eu,\"p,\"\"1\"\"\n2\",\r\nB,https://b.com,,s");
        assert_eq!(r.len(), 3);
        assert_eq!(r[1], ["A", "https://a.com/x", "eu", "p,\"1\"\n2", ""]);
        assert_eq!(r[2], ["B", "https://b.com", "", "s"]);
    }

    #[test]
    fn importa_sem_repetir() {
        let mut all = vec![];
        let t = "name,url,username,password\na,https://www.a.com/login?x=1,eu,1\nb,android://x@com.app/,eu,2\nc,https://c.com,eu,\nd,https://www.a.com/,tu,4\n";
        assert_eq!(merge(&mut all, t).unwrap(), (2, 2));
        assert_eq!(merge(&mut all, "url,username,password\nhttps://www.a.com,eu,novo").unwrap(), (1, 0));
        assert_eq!((all.len(), all[0].site.as_str(), all[0].pass.as_str(), all[1].id), (2, "https://www.a.com", "novo", 2));
        assert!(merge(&mut all, "nome,idade\nx,1").is_err());
    }

    #[test]
    fn senha_so_no_site_certo() {
        let f = |s: &str, p: &str| fits(s, &Url::parse(p).unwrap());
        assert!(f("https://www.a.com", "https://a.com/entrar"));
        assert!(f("https://a.com", "https://login.a.com/"));
        assert!(f("https://conta.a.com", "https://a.com/"));
        assert!(f("http://a.com", "https://a.com/"));
        for (s, p) in [
            ("https://a.com", "http://a.com/"),
            ("https://a.com", "https://xa.com/"),
            ("https://a.com", "https://a.com.golpe.net/"),
            ("https://x.a.com", "https://y.a.com/"),
            ("https://a.com", "https://a.com:8443/"),
            ("http://192.168.0.1", "http://168.0.1/"),
        ] {
            assert!(!f(s, p), "{s} {p}");
        }
    }

    #[cfg(windows)]
    #[test]
    fn cofre_fecha_e_abre() {
        let s = seal::close(b"segredo-123").unwrap();
        assert!(!s.windows(7).any(|w| w == b"segredo"));
        assert_eq!(seal::open(&s).unwrap(), b"segredo-123");
        assert!(seal::open(&s[..s.len() - 3]).is_err());
    }
}
