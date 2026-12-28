// Estudo: leitor de PDF próprio e pincel por cima dos sites.
//
// O leitor é servido pelo próprio Orla em http://orla-pdf.localhost, só para as abas. Cada PDF
// aberto ganha um código impossível de adivinhar; sem ele, nenhuma página lê ou grava nada.
// As anotações ficam em "notas/", uma por PDF (pelo conteúdo) ou por endereço de site.

use crate::{library, text_err, Conf, Download, Shared, R};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::hash::{BuildHasher, Hasher};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::time::Duration;
use tauri::http::{Method, Request, Response};
use tauri::{AppHandle, Manager, Url, Webview};

pub const SCHEME: &str = "orla-pdf";
const HOST: &str = "orla-pdf.localhost";
const CSP: &str = "default-src 'none'; script-src 'self' 'wasm-unsafe-eval'; style-src 'self' 'unsafe-inline'; img-src 'self' data: blob:; font-src 'self' data: blob:; connect-src 'self'; worker-src 'self'; form-action 'none'; base-uri 'none'; frame-ancestors 'none'";

struct File {
    path: PathBuf,
    size: u64,
    /// Identifica o conteúdo: o mesmo PDF, em qualquer lugar, tem as mesmas anotações.
    key: String,
}

struct Doc {
    name: String,
    url: String,
    private: bool,
    file: OnceLock<R<File>>,
}

static DOCS: Mutex<Option<HashMap<String, Arc<Doc>>>> = Mutex::new(None);
/// Endereços que o leitor não conseguiu baixar: ficam com o leitor simples do motor.
static PLAIN: Mutex<Vec<String>> = Mutex::new(vec![]);
/// Webviews com o pincel carregado -> está ligado?
static INK: Mutex<Option<HashMap<String, bool>>> = Mutex::new(None);

fn held<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

fn token() -> String {
    // Cada RandomState nasce com chaves aleatórias do sistema.
    (0..2).map(|i| { let mut h = std::hash::RandomState::new().build_hasher(); h.write_u8(i); format!("{:016x}", h.finish()) }).collect()
}

struct Fnv(u64, u64);
impl Fnv {
    fn new() -> Self {
        Fnv(0xcbf29ce484222325, 0)
    }
    fn add(&mut self, b: &[u8]) {
        for x in b {
            self.0 = (self.0 ^ *x as u64).wrapping_mul(0x100000001b3);
        }
        self.1 += b.len() as u64;
    }
    fn key(&self) -> String {
        format!("{:016x}-{:x}", self.0, self.1)
    }
}

/// Limpa os PDFs baixados na última vez. As anotações ficam.
pub fn init(app: &AppHandle) {
    let _ = std::fs::remove_dir_all(library::data_dir(app).join("pdf"));
}

fn add(name: String, url: String, private: bool) -> (Arc<Doc>, Url) {
    let doc = Arc::new(Doc { name, url, private, file: OnceLock::new() });
    let t = token();
    held(&DOCS).get_or_insert_default().insert(t.clone(), doc.clone());
    (doc, Url::parse(&format!("http://{HOST}/pdf.html?d={t}")).unwrap())
}

fn find(u: &Url) -> Option<Arc<Doc>> {
    let d = u.query_pairs().find(|(k, _)| k == "d")?.1;
    held(&DOCS).as_ref()?.get(d.as_ref()).cloned()
}

/// Página do leitor -> endereço verdadeiro do PDF.
pub fn original(url: &str) -> Option<String> {
    let u = Url::parse(url).ok().filter(|u| u.host_str() == Some(HOST))?;
    Some(find(&u).map(|d| d.url.clone()).unwrap_or_default())
}

pub fn is_pdf_path(p: &Path) -> bool {
    p.extension().is_some_and(|e| e.eq_ignore_ascii_case("pdf"))
}

/// Se o endereço é um PDF do computador, devolve o leitor já com ele.
pub fn local(url: &Url, private: bool) -> Option<Url> {
    if url.scheme() != "file" {
        return None;
    }
    let path = url.to_file_path().ok().filter(|p| is_pdf_path(p))?;
    let name = path.file_name()?.to_string_lossy().into_owned();
    let (doc, u) = add(name, url.to_string(), private);
    std::thread::spawn(move || {
        let read = || -> std::io::Result<File> {
            let mut f = std::fs::File::open(&path)?;
            let (mut h, mut buf) = (Fnv::new(), vec![0; 1 << 20]);
            loop {
                let n = f.read(&mut buf)?;
                if n == 0 {
                    break;
                }
                h.add(&buf[..n]);
            }
            Ok(File { path: path.clone(), size: h.1, key: h.key() })
        };
        let _ = doc.file.set(read().map_err(|_| "Não encontrei este PDF. Ele foi movido ou apagado?".into()));
    });
    Some(u)
}

pub struct Fetch {
    pub url: String,
    /// Os mesmos cabeçalhos que o motor enviou (login do site, por exemplo).
    pub headers: Vec<(&'static str, String)>,
    pub disposition: String,
}

/// Uma página inteira respondeu com PDF: abre no leitor do Orla.
pub fn on_pdf(app: &AppHandle, label: &str, f: Fetch) {
    if held(&PLAIN).contains(&f.url) {
        return;
    }
    let (app, label) = (app.clone(), label.to_string());
    std::thread::spawn(move || {
        let Some(wv) = app.get_webview(&label) else { return };
        let private = is_private(&app, &label);
        let (doc, u) = add(pdf_name(&f), f.url.clone(), private);
        if wv.navigate(u).is_err() {
            return;
        }
        match download(&app, &f) {
            Ok(file) => drop(doc.file.set(Ok(file))),
            Err(e) => {
                eprintln!("Orla: PDF pelo leitor simples: {e}");
                held(&PLAIN).push(f.url.clone());
                let _ = doc.file.set(Err("Abrindo de outro jeito…".into()));
                if let Ok(u) = Url::parse(&f.url) {
                    let _ = wv.navigate(u);
                }
            }
        }
    });
}

/// Rede de segurança: a página já carregou e é um PDF no leitor simples (acontece na primeira
/// página da aba e em respostas do cache). Só troca de leitor depois de conseguir baixar.
fn check_loaded(app: &AppHandle, wv: &Webview) {
    let (h, w) = (app.clone(), wv.clone());
    let _ = wv.eval_with_callback("[document.contentType, navigator.userAgent]", move |r| {
        let Ok((kind, agent)) = serde_json::from_str::<(String, String)>(&r) else { return };
        if kind != "application/pdf" {
            return;
        }
        let (app, wv) = (h.clone(), w.clone());
        std::thread::spawn(move || {
            let Ok(url) = wv.url() else { return };
            if held(&PLAIN).iter().any(|u| u == url.as_str()) {
                return;
            }
            let cookies = wv.cookies_for_url(url.clone()).unwrap_or_default();
            let cookies: Vec<String> = cookies.iter().map(|c| format!("{}={}", c.name(), c.value())).collect();
            let mut headers = vec![("User-Agent", agent)];
            if !cookies.is_empty() {
                headers.push(("Cookie", cookies.join("; ")));
            }
            let f = Fetch { url: url.to_string(), headers, disposition: String::new() };
            match download(&app, &f) {
                // A pessoa pode ter ido para outra página enquanto baixava.
                Ok(file) if wv.url().is_ok_and(|u| u == url) => {
                    let (doc, u) = add(pdf_name(&f), f.url, is_private(&app, wv.label()));
                    let _ = doc.file.set(Ok(file));
                    let _ = wv.navigate(u);
                }
                Ok(file) => drop(std::fs::remove_file(file.path)),
                Err(_) => held(&PLAIN).push(f.url),
            }
        });
    });
}

fn pdf_name(f: &Fetch) -> String {
    let given = f.disposition.split(';').find_map(|p| p.trim().strip_prefix("filename=")).map(|n| n.trim_matches('"').to_string());
    let last = || {
        let u = Url::parse(&f.url).ok()?;
        let s = u.path_segments()?.next_back()?.replace('+', " ");
        let q = url::form_urlencoded::parse(format!("n={}", s.replace('&', "%26")).as_bytes()).next()?.1.into_owned();
        Some(q)
    };
    given.or_else(last).filter(|n| !n.is_empty()).unwrap_or("Documento.pdf".into())
}

fn download(app: &AppHandle, f: &Fetch) -> R<File> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .tls_config(ureq::tls::TlsConfig::builder().provider(ureq::tls::TlsProvider::NativeTls).root_certs(ureq::tls::RootCerts::PlatformVerifier).build())
        // Sem redirecionar: os cabeçalhos de login são só deste endereço.
        .max_redirects(0)
        .timeout_connect(Some(Duration::from_secs(20)))
        .build()
        .into();
    let mut req = agent.get(&f.url);
    for (k, v) in &f.headers {
        req = req.header(*k, v);
    }
    let mut res = req.call().map_err(text_err)?;
    let mut body = res.body_mut().with_config().limit(1 << 30).reader();
    let dir = library::data_dir(app).join("pdf");
    std::fs::create_dir_all(&dir).map_err(text_err)?;
    let path = dir.join(token());
    let mut out = std::fs::File::create(&path).map_err(text_err)?;
    let (mut h, mut buf, mut ok) = (Fnv::new(), vec![0; 1 << 18], false);
    let r = loop {
        let n = match body.read(&mut buf) {
            Ok(0) => break Ok(()),
            Ok(n) => n,
            Err(e) => break Err(text_err(e)),
        };
        ok = ok || buf[..n].windows(5).any(|w| w == b"%PDF-");
        if !ok && h.1 > 4096 {
            break Ok(());
        }
        h.add(&buf[..n]);
        if let Err(e) = out.write_all(&buf[..n]) {
            break Err(text_err(e));
        }
    };
    drop(out);
    if let Err(e) = r.and_then(|_| ok.then_some(()).ok_or("a resposta não é um PDF".into())) {
        let _ = std::fs::remove_file(&path);
        return Err(e);
    }
    Ok(File { path, size: h.1, key: h.key() })
}

// ---------- Páginas do leitor ----------

pub fn serve(app: &AppHandle, label: &str, req: Request<Vec<u8>>, reply: impl FnOnce(Response<Vec<u8>>) + Send + 'static) {
    let send = |code: u16, mime: &str, body: Vec<u8>| {
        Response::builder()
            .status(code)
            .header("Content-Type", mime)
            .header("Content-Security-Policy", CSP)
            .header("X-Content-Type-Options", "nosniff")
            .header("X-Frame-Options", "DENY")
            .header("Cross-Origin-Resource-Policy", "same-origin")
            .header("Cache-Control", "no-store")
            .body(body)
            .unwrap()
    };
    let Ok(url) = Url::parse(&req.uri().to_string()) else { return reply(send(400, "text/plain", vec![])) };
    if label == "ui" {
        return reply(send(403, "text/plain", vec![]));
    }
    if let Some(what) = url.path().strip_prefix("/api/").map(String::from) {
        let app = app.clone();
        std::thread::spawn(move || {
            reply(match api(&app, &what, &url, req) {
                Ok((mime, b)) => send(200, mime, b),
                Err(e) => send(404, "text/plain; charset=utf-8", e.into_bytes()),
            })
        });
        return;
    }
    let path = url.path().trim_start_matches('/');
    let found = (!path.contains("..")).then(|| app.asset_resolver().get(format!("estudo/{path}"))).flatten();
    reply(match found {
        Some(a) => {
            // O tipo vem da extensão: "mjs" e "wasm" precisam ser exatos.
            let mime = match path.rsplit('.').next() {
                Some("mjs" | "js") => "text/javascript",
                Some("wasm") => "application/wasm",
                _ => a.mime_type.as_str(),
            };
            send(200, mime, a.bytes)
        }
        None => send(404, "text/plain", vec![]),
    })
}

fn api(app: &AppHandle, what: &str, url: &Url, req: Request<Vec<u8>>) -> R<(&'static str, Vec<u8>)> {
    let doc = find(url).ok_or("Este PDF foi fechado. Abra de novo.")?;
    let file = doc.file.wait().as_ref().map_err(|e| e.clone())?;
    let post = req.method() == Method::POST;
    let num = |k: &str| url.query_pairs().find(|(n, _)| n == k).and_then(|(_, v)| v.parse::<u64>().ok());
    let notes = format!("notas/pdf-{}.json", file.key);
    match what {
        "meta" => {
            let theme = lock!(app, Conf).theme.clone();
            let saved: Option<Value> = if doc.private { None } else { library::read(app, &notes) };
            let m = json!({ "name": doc.name, "size": file.size, "dark": match theme.as_str() { "dark" => Some(true), "light" => Some(false), _ => None }, "notes": saved });
            Ok(("application/json", m.to_string().into_bytes()))
        }
        "bytes" => {
            let (from, to) = (num("from").unwrap_or(0), num("to").unwrap_or(0).min(file.size));
            let n = to.checked_sub(from).filter(|n| *n <= 64 << 20).ok_or("intervalo inválido")?;
            let mut f = std::fs::File::open(&file.path).map_err(text_err)?;
            f.seek(SeekFrom::Start(from)).map_err(text_err)?;
            let mut b = vec![0; n as usize];
            f.read_exact(&mut b).map_err(text_err)?;
            Ok(("application/octet-stream", b))
        }
        "save" if post => {
            if !doc.private {
                let v: Value = serde_json::from_slice(req.body()).map_err(text_err)?;
                store(app, &notes, &v)?;
            }
            Ok(("text/plain", vec![]))
        }
        "export" if post => {
            if !req.body().starts_with(b"%PDF-") {
                return Err("não é um PDF".into());
            }
            let dir = crate::downloads_dir(app);
            let stem = Path::new(&doc.name).file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
            let name = format!("{} (anotado).pdf", crate::apps::safe_name(&stem));
            let path = crate::free_path(&dir, &name, |_| false);
            std::fs::write(&path, req.body()).map_err(text_err)?;
            let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
            {
                let mut s = lock!(app, Shared);
                s.next += 1;
                let id = s.next;
                s.downloads.insert(0, Download { id, name: name.clone(), url: doc.url.clone(), path, state: "done".into(), private: doc.private, win: "main".into(), ..Default::default() });
            }
            crate::downloads_changed(app, "main");
            Ok(("text/plain; charset=utf-8", name.into_bytes()))
        }
        _ => Err("pedido desconhecido".into()),
    }
}

fn store(app: &AppHandle, name: &str, v: &Value) -> R<()> {
    let empty = v["items"].as_array().is_none_or(|a| a.is_empty()) && v["page"].as_u64().unwrap_or(1) <= 1;
    let path = library::data_dir(app).join(name);
    if empty {
        let _ = std::fs::remove_file(path);
        return Ok(());
    }
    std::fs::create_dir_all(path.parent().unwrap()).map_err(text_err)?;
    library::write(app, name, v)
}

// ---------- Pincel nos sites ----------

#[derive(Serialize, Deserialize)]
struct Page {
    u: String,
    items: Value,
}

#[derive(Deserialize)]
struct Taken {
    on: bool,
    save: Vec<Page>,
    want: Option<String>,
    pen: Option<Value>,
}

fn site_file(url: &str) -> String {
    let mut h = Fnv::new();
    h.add(url.as_bytes());
    format!("notas/site-{}.json", h.key())
}

fn page_url(u: &Url) -> String {
    let mut u = u.clone();
    if !u.fragment().is_some_and(|f| f.starts_with(['/', '!'])) {
        u.set_fragment(None);
    }
    u.into()
}

fn site_notes(app: &AppHandle, url: &str) -> Option<Value> {
    library::read::<Page>(app, &site_file(url)).filter(|p| p.u == url).map(|p| p.items)
}

fn is_private(app: &AppHandle, label: &str) -> bool {
    label.strip_prefix("tab-").and_then(|n| n.parse().ok()).and_then(|id| crate::tab(app, id)).is_some_and(|t| t.private)
}

fn script(app: &AppHandle, wv: &Webview, url: &Url) -> String {
    let private = is_private(app, wv.label());
    let opts = json!({
        "button": wv.label().starts_with("app-"),
        "items": if private { None } else { site_notes(app, &page_url(url)) },
        "pen": library::read::<Value>(app, "caneta.json"),
    });
    format!("(() => {{ if (globalThis.__orlaInk) return;\n{}\n{}\norlaPage({opts}); }})();", include_str!("../../ui/estudo/ink.js"), include_str!("../../ui/estudo/page.js"))
}

/// Página terminou de carregar: mostra os desenhos dela e mantém a caneta ligada entre as páginas.
pub fn on_loaded(app: &AppHandle, wv: &Webview, url: &Url) {
    check_loaded(app, wv);
    let on = held(&INK).as_ref().and_then(|m| m.get(wv.label()).copied()).unwrap_or(false);
    let known = !is_private(app, wv.label()) && library::data_dir(app).join(site_file(&page_url(url))).exists();
    if on || known || wv.label().starts_with("app-") {
        let js = script(app, wv, url);
        let _ = wv.eval(format!("{js}{}", if on { "globalThis.__orlaInk?.toggle(true);" } else { "" }));
        watch(app, wv.label(), on);
    }
}

pub fn toggle(app: &AppHandle, wv: &Webview) -> R<()> {
    let url = wv.url().map_err(text_err)?;
    if url.host_str() == Some(HOST) {
        return pdf(wv, "ink()");
    }
    let (h, label) = (app.clone(), wv.label().to_string());
    wv.eval_with_callback(format!("{}\n!!globalThis.__orlaInk?.toggle()", script(app, wv, &url)), move |r| watch(&h, &label, r == "true")).map_err(text_err)
}

/// Pede algo ao leitor de PDF aberto na aba.
pub fn pdf(wv: &Webview, what: &str) -> R<()> {
    wv.eval(format!("globalThis.__orlaPdf?.{what}")).map_err(text_err)
}

fn watch(app: &AppHandle, label: &str, on: bool) {
    let start = {
        let mut m = held(&INK);
        let start = m.is_none();
        m.get_or_insert_default().insert(label.into(), on);
        start
    };
    show(app, label, on);
    if start {
        let app = app.clone();
        std::thread::spawn(move || loop {
            std::thread::sleep(Duration::from_millis(1200));
            let labels: Vec<String> = held(&INK).iter().flat_map(|m| m.keys().cloned()).collect();
            for l in labels {
                match app.get_webview(&l) {
                    Some(wv) => collect(&app, wv),
                    None => drop(held(&INK).as_mut().and_then(|m| m.remove(&l))),
                }
            }
        });
    }
}

fn show(app: &AppHandle, label: &str, on: bool) {
    if let Some(id) = label.strip_prefix("tab-").and_then(|n| n.parse().ok()) {
        if crate::tab(app, id).is_some_and(|t| t.ink != on) {
            crate::update(app, id, |t| t.ink = on);
        }
    }
}

/// Busca na página o que mudou e guarda. O que vem de lá não é confiável: confere site e tamanho.
fn collect(app: &AppHandle, wv: Webview) {
    let (h, w) = (app.clone(), wv.clone());
    let _ = wv.eval_with_callback("globalThis.__orlaInk?.take()", move |r| {
        if r.len() > 8 << 20 {
            return;
        }
        let Ok(t) = serde_json::from_str::<Taken>(&r) else { return };
        let (h, w) = (h.clone(), w.clone());
        // Fora da thread principal: grava em disco e consulta a webview.
        std::thread::spawn(move || {
            let Ok(url) = w.url() else { return };
            let same = |u: &str| Url::parse(u).is_ok_and(|u| u.origin() == url.origin());
            if let Some(on) = held(&INK).as_mut().and_then(|m| m.get_mut(w.label())) {
                *on = t.on;
            }
            show(&h, w.label(), t.on);
            if let Some(p) = t.pen.filter(|p| p.to_string().len() < 300) {
                let _ = library::write(&h, "caneta.json", &p);
            }
            if is_private(&h, w.label()) {
                return;
            }
            for p in t.save.into_iter().filter(|p| same(&p.u) && p.items.is_array()) {
                let _ = store(&h, &site_file(&p.u), &json!(p));
            }
            if let Some(u) = t.want.filter(|u| same(u)) {
                if let Some(items) = site_notes(&h, &u) {
                    let _ = w.eval(format!("globalThis.__orlaInk?.load({}, {items})", json!(u)));
                }
            }
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codigos_e_nomes() {
        assert_ne!(token(), token());
        assert_eq!(token().len(), 32);
        let f = |url: &str, d: &str| pdf_name(&Fetch { url: url.into(), headers: vec![], disposition: d.into() });
        assert_eq!(f("https://a.com/x/Prova%20PAES.pdf?k=1", ""), "Prova PAES.pdf");
        assert_eq!(f("https://a.com/ver", "inline; filename=\"gabarito.pdf\""), "gabarito.pdf");
        assert_eq!(f("https://a.com/", ""), "Documento.pdf");
    }

    #[test]
    fn endereco_da_questao() {
        let p = |s: &str| page_url(&Url::parse(s).unwrap());
        assert_eq!(p("https://a.com/q?n=1#topo"), "https://a.com/q?n=1");
        assert_eq!(p("https://a.com/#/questao/5"), "https://a.com/#/questao/5");
    }

    #[test]
    fn so_pdf_do_computador() {
        let l = |s: &str| local(&Url::parse(s).unwrap(), false);
        assert!(l("https://a.com/x.pdf").is_none());
        assert!(l("file:///C:/x.html").is_none());
        let u = l("file:///C:/nao-existe/x.PDF").unwrap();
        assert_eq!(original(u.as_str()).unwrap(), "file:///C:/nao-existe/x.PDF");
        assert!(original("https://a.com/").is_none());
    }
}
