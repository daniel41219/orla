// Orla: navegador leve, de código aberto, com privacidade ligada por padrão.
//
// - Uma janela sem moldura ("main") com a webview de interface ("ui"), que ocupa tudo e
//   desenha barra, abas, barra lateral, página inicial e Configurações.
// - Cada site aberto é outra webview ("tab-N") por cima, na área de conteúdo. Abas vazias
//   ou ainda não visitadas não têm webview, então não gastam memória.
// - Só a "ui" chama comandos (veja `guard`), e ela usa um perfil separado do dos sites.
// - "keeper" é uma webview escondida que mantém o perfil dos sites pronto (extensões, cookies).

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

macro_rules! lock {
    ($app:expr, $t:ty) => {
        $app.state::<$t>().inner().lock().unwrap_or_else(|e| e.into_inner())
    };
}

mod apps;
mod blocker;
mod engine;
mod extensions;
mod library;
mod passwords;
mod settings;
mod study;

use extensions::{Installed, Pending};
use library::Library;
use serde::{Deserialize, Serialize};
use settings::Settings;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use tauri::webview::{DownloadEvent, NewWindowResponse, PageLoadEvent, WebviewBuilder};
use tauri::window::WindowBuilder;
use tauri::{AppHandle, Emitter, LogicalPosition, LogicalSize, Manager, Url, Webview, WebviewUrl, WindowEvent};
use tauri_plugin_dialog::DialogExt;

/// Medidas da interface, em pixels lógicos. Iguais às de ui/style.css.
const TOOLBAR: f64 = 52.0;
const TABS: f64 = 40.0;
const SIDEBAR: f64 = 300.0;

#[derive(Clone, Serialize)]
struct Tab {
    id: u32,
    title: String,
    url: String,
    loading: bool,
    blocked: u32,
    icon: Option<String>,
    private: bool,
    back: bool,
    forward: bool,
    zoom: f64,
    /// Aberto no leitor de PDF do Orla.
    pdf: bool,
    /// Caneta ligada na página.
    ink: bool,
    /// Contas com senha importada para este site.
    logins: usize,
    /// Pedida por uma página e ainda em branco.
    #[serde(skip)]
    waiting: bool,
    /// Já tem webview? Abas restauradas só carregam quando são abertas.
    #[serde(skip)]
    live: bool,
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct Download {
    id: u32,
    name: String,
    url: String,
    path: PathBuf,
    /// active | done | failed | canceled
    state: String,
    got: i64,
    /// 0 = o site não informou o tamanho.
    total: i64,
    /// De uma aba privada: não vai para o disco.
    #[serde(skip)]
    private: bool,
    /// Janela em que começou; vazio = de uma vez anterior em que o Orla abriu.
    #[serde(skip)]
    win: String,
    /// Aba que começou.
    #[serde(skip)]
    tab: Option<u32>,
    /// O motor não avisa mais nada sobre este: vale só o disco.
    #[serde(skip)]
    deaf: bool,
}

#[derive(Default)]
struct State {
    tabs: Vec<Tab>,
    active: Option<u32>,
    next: u32,
    /// Configurações abertas: a página fica escondida.
    panel: bool,
    sidebar: bool,
    fullscreen: bool,
    closed: Vec<String>,
    downloads: Vec<Download>,
    pending: Option<Pending>,
    /// Menu aberto: qual e onde (canto direito, em pixels lógicos da janela).
    menu: (String, f64, f64),
    menu_closed: Option<std::time::Instant>,
}

#[derive(Clone, Serialize)]
struct Snapshot {
    tabs: Vec<Tab>,
    active: Option<u32>,
    panel: bool,
    sidebar: bool,
}

#[derive(Serialize, Deserialize, Default)]
struct Session {
    tabs: Vec<(String, String)>,
    active: usize,
}

type Shared = Mutex<State>;
type Lib = Mutex<Library>;
type Conf = Mutex<Settings>;

/// Histórico ou sessão mudaram e ainda não foram para o disco.
static DIRTY: AtomicBool = AtomicBool::new(false);

/// A pessoa confirmou que quer fechar com um download no meio.
static LEAVE: AtomicBool = AtomicBool::new(false);

type R<T> = Result<T, String>;

fn text_err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

fn is_web(u: &Url) -> bool {
    matches!(u.scheme(), "http" | "https")
}

/// Transforma o que a pessoa digitou em um endereço: URL, domínio ou busca.
fn resolve_input(input: &str, search: &str) -> Option<Url> {
    let s = input.trim();
    if s.is_empty() {
        return None;
    }
    if let Ok(u) = Url::parse(s) {
        if matches!(u.scheme(), "http" | "https" | "chrome-extension" | "file") {
            return Some(u);
        }
    }
    let name = s.split(['/', '?', '#']).next().unwrap_or("");
    let bare = name.split(':').next().unwrap_or("");
    let local = bare == "localhost" || bare.parse::<std::net::Ipv4Addr>().is_ok();
    let domain = bare.contains('.')
        && bare.split('.').all(|p| !p.is_empty())
        && bare.rsplit('.').next().is_some_and(|tld| tld.len() > 1 && !tld.bytes().all(|b| b.is_ascii_digit()));
    if !s.contains(char::is_whitespace) && (local || domain) {
        if let Ok(u) = Url::parse(&format!("{}://{s}", if local { "http" } else { "https" })) {
            return Some(u);
        }
    }
    let q: String = url::form_urlencoded::byte_serialize(s.as_bytes()).collect();
    Url::parse(&format!("{search}{q}")).ok()
}

// ---------- Avisos para a interface ----------

fn snapshot(app: &AppHandle) -> Snapshot {
    let s = lock!(app, Shared);
    Snapshot { tabs: s.tabs.clone(), active: s.active, panel: s.panel, sidebar: s.sidebar }
}

fn emit(app: &AppHandle) {
    let _ = app.emit_to("ui", "tabs", snapshot(app));
}

fn update(app: &AppHandle, id: u32, f: impl FnOnce(&mut Tab)) {
    if let Some(t) = lock!(app, Shared).tabs.iter_mut().find(|t| t.id == id) {
        f(t);
    }
    emit(app);
}

fn tab(app: &AppHandle, id: u32) -> Option<Tab> {
    lock!(app, Shared).tabs.iter().find(|t| t.id == id).cloned()
}

fn active_tab(app: &AppHandle) -> Option<Tab> {
    let s = lock!(app, Shared);
    s.tabs.iter().find(|t| Some(t.id) == s.active).cloned()
}

fn view(app: &AppHandle, id: u32) -> Option<Webview> {
    app.get_webview(&format!("tab-{id}"))
}

fn active_view(app: &AppHandle) -> Option<Webview> {
    view(app, active_tab(app)?.id)
}

fn ask_ui(app: &AppHandle, what: &str) {
    if let Some(ui) = app.get_webview("ui") {
        let _ = ui.set_focus();
    }
    let _ = app.emit_to("ui", "ask", what);
}

fn library_changed(app: &AppHandle) -> R<()> {
    library::write(app, "library.json", &*lock!(app, Lib))?;
    let _ = app.emit_to("ui", "library", ());
    Ok(())
}

// ---------- Eventos do motor ----------

pub(crate) fn add_blocked(app: &AppHandle, id: u32) {
    let n = {
        let mut s = lock!(app, Shared);
        let Some(t) = s.tabs.iter_mut().find(|t| t.id == id) else { return };
        t.blocked += 1;
        t.blocked
    };
    let _ = app.emit_to("ui", "blocked", (id, n));
}

pub(crate) fn on_source(app: &AppHandle, id: u32, url: &str) {
    let pdf = study::original(url);
    let is_pdf = pdf.is_some();
    let url = pdf.as_deref().unwrap_or(if url == "about:blank" { "" } else { url });
    let saved = lock!(app, Lib).icon(url).cloned();
    let logins = if is_pdf { 0 } else { passwords::for_page(url).len() };
    update(app, id, |t| {
        if library::host(&t.url) != library::host(url) || t.icon.is_none() {
            t.icon = saved;
        }
        t.url = url.to_string();
        t.pdf = is_pdf;
        t.logins = logins;
    });
    DIRTY.store(true, Ordering::Relaxed);
}

pub(crate) fn on_history(app: &AppHandle, id: u32, back: bool, forward: bool) {
    update(app, id, |t| (t.back, t.forward) = (back, forward));
}

pub(crate) fn on_favicon(app: &AppHandle, id: u32, page: &str, png: String) {
    let Some(t) = tab(app, id) else { return };
    let h = if t.pdf { String::new() } else { library::host(page) };
    if !t.private && !h.is_empty() {
        let new = lock!(app, Lib).icons.insert(h, png.clone()).is_none();
        if new {
            let _ = app.emit_to("ui", "library", ());
        }
        DIRTY.store(true, Ordering::Relaxed);
    }
    update(app, id, |t| t.icon = Some(png));
}

/// Vídeo em tela cheia: a página ocupa o monitor inteiro.
pub(crate) fn on_fullscreen(app: &AppHandle, on: bool) {
    lock!(app, Shared).fullscreen = on;
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        if let Some(w) = app.get_window("main") {
            let _ = w.set_fullscreen(on);
        }
        layout(&app);
    });
}

fn on_download(app: &AppHandle, win: &str, from: Option<u32>, ev: DownloadEvent<'_>) -> bool {
    let ended = matches!(ev, DownloadEvent::Finished { .. });
    match ev {
        DownloadEvent::Requested { url, destination } => {
            let dir = downloads_dir(app);
            let page = from.and_then(|i| tab(app, i));
            let private = page.as_ref().is_some_and(|t| t.private);
            let deaf = page.is_some_and(|t| t.waiting);
            let name = destination.file_name().and_then(|n| n.to_str()).unwrap_or("download").to_string();
            let mut s = lock!(app, Shared);
            // A conexão caiu e o motor está tentando de novo: continua na mesma linha da lista.
            let again = s.downloads.iter().position(|d| d.state == "active" && d.tab == from && d.url == url.as_str() && !engine::receiving(d.id));
            let old = again.map(|i| s.downloads.remove(i).id);
            let path = free_path(&dir, &name, |p| s.downloads.iter().any(|d| d.state == "active" && d.path == p));
            *destination = path.clone();
            let id = old.unwrap_or_else(|| {
                s.next += 1;
                let (h, id) = (app.clone(), s.next);
                std::thread::spawn(move || watch_file(&h, id));
                id
            });
            let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or(name);
            s.downloads.insert(0, Download { id, name, url: url.to_string(), path, state: "active".into(), private, win: win.into(), tab: from, deaf, ..Default::default() });
        }
        DownloadEvent::Finished { url, path, success } => {
            let mut s = lock!(app, Shared);
            let same = |d: &&mut Download| d.state == "active" && path.as_ref().map_or_else(|| d.url == url.as_str() && !d.deaf && !engine::receiving(d.id), |p| *p == d.path);
            if let Some(d) = s.downloads.iter_mut().find(same) {
                d.state = if success { "done" } else { "failed" }.into();
                if success {
                    d.got = std::fs::metadata(&d.path).map_or(d.got, |m| m.len() as i64);
                }
            }
        }
        _ => {}
    }
    downloads_changed(app, win);
    if let Some(id) = from {
        after_download(app, id, ended);
    }
    true
}

/// O download depende da página que o começou: fechada a aba, ela fica escondida até o arquivo terminar.
fn after_download(app: &AppHandle, id: u32, ended: bool) {
    let h = app.clone();
    std::thread::spawn(move || {
        let _ = h.clone().run_on_main_thread(move || match tab(&h, id) {
            // Aba que a página abriu só para baixar: ficaria em branco.
            Some(t) if t.waiting => {
                close_tab(&h, id);
            }
            None if ended && !downloading(&h, id) => {
                if let Some(wv) = view(&h, id) {
                    let _ = wv.close();
                }
            }
            _ => {}
        });
    });
}

/// Rede de segurança: nem todo fim chega pelo motor. Ele desliga os avisos da aba que virou download e às vezes
/// não conta que a conexão caiu de vez. Aqui se confere pelo arquivo no disco.
fn watch_file(app: &AppHandle, id: u32) {
    let (mut free, mut seen) = (0, false);
    loop {
        std::thread::sleep(std::time::Duration::from_millis(300));
        let Some(d) = lock!(app, Shared).downloads.iter().find(|d| d.id == id).cloned() else { return };
        if d.state == "done" || d.state == "failed" {
            return;
        }
        let size = std::fs::metadata(&d.path).ok().map(|m| m.len() as i64);
        seen |= size.is_some();
        // Enquanto baixa, o motor segura o arquivo aberto.
        free = if size.is_some() && !in_use(&d.path) || size.is_none() { free + 1 } else { 0 };
        if d.state == "canceled" {
            let shared = lock!(app, Shared).downloads.iter().any(|o| o.id > id && o.path == d.path);
            if free >= 2 || shared {
                // Só o pedaço deste download; se o antivírus segurar o arquivo, tenta de novo.
                if !shared && seen && size.is_some() && std::fs::remove_file(&d.path).is_err() {
                    continue;
                }
                return;
            }
            continue;
        }
        if let Some(n) = size.filter(|n| *n > d.got) {
            on_progress(app, id, n, d.total);
        }
        // Sem arquivo ainda: pode só estar começando.
        if free < if !seen { 100 } else if d.deaf { 3 } else { 10 } {
            continue;
        }
        // Com o motor atento, só vale se ele também diz que parou: ele pode estar verificando o arquivo.
        if !d.deaf {
            let (tx, rx) = std::sync::mpsc::channel();
            let _ = app.run_on_main_thread(move || {
                let _ = tx.send(engine::receiving(id));
            });
            if rx.recv().unwrap_or(true) {
                continue;
            }
        }
        let got = size.unwrap_or(0);
        let ok = size.is_some() && (d.total == 0 || got >= d.total);
        if let Some(d) = lock!(app, Shared).downloads.iter_mut().find(|d| d.id == id && d.state == "active") {
            d.state = if ok { "done" } else { "failed" }.into();
            d.got = got;
        }
        downloads_changed(app, &d.win);
        if let Some(t) = d.tab {
            after_download(app, t, true);
        }
        return;
    }
}

#[cfg(windows)]
fn in_use(p: &std::path::Path) -> bool {
    use std::os::windows::fs::OpenOptionsExt;
    std::fs::OpenOptions::new().read(true).share_mode(0).open(p).is_err()
}
#[cfg(not(windows))]
fn in_use(_: &std::path::Path) -> bool {
    false
}

fn downloading(app: &AppHandle, tab: u32) -> bool {
    lock!(app, Shared).downloads.iter().any(|d| d.state == "active" && d.tab == Some(tab))
}

/// Um download começou, terminou ou foi cancelado: guarda a lista e mostra o aviso na janela dele.
fn downloads_changed(app: &AppHandle, win: &str) {
    save_downloads(app);
    let _ = app.emit_to("ui", "downloads", ());
    let (h, win) = (app.clone(), win.to_string());
    std::thread::spawn(move || {
        if let Err(e) = commands::card(&h, &win) {
            eprintln!("Orla: aviso de download: {e}");
        }
    });
}

fn save_downloads(app: &AppHandle) {
    let list: Vec<Download> = lock!(app, Shared).downloads.iter().filter(|d| !d.private).take(100).cloned().collect();
    let _ = library::write(app, "downloads.json", &list);
}

/// O download que está sendo gravado neste arquivo.
fn download_id(app: &AppHandle, path: &str) -> Option<u32> {
    let p = std::path::Path::new(path);
    lock!(app, Shared).downloads.iter().find(|d| d.state == "active" && d.path == p).map(|d| d.id)
}

fn on_progress(app: &AppHandle, id: u32, got: i64, total: i64) {
    let win = {
        let mut s = lock!(app, Shared);
        let Some(d) = s.downloads.iter_mut().find(|d| d.id == id && d.state == "active") else { return };
        (d.got, d.total) = (got.max(0), total.max(0));
        d.win.clone()
    };
    let _ = app.emit_to("ui", "downloads", ());
    if let Some(c) = app.get_webview(&format!("aviso-{win}")) {
        let _ = c.eval("window.go?.()");
    }
}

fn downloads_dir(app: &AppHandle) -> PathBuf {
    let own = || library::data_dir(app).join("downloads");
    let test = cfg!(debug_assertions) && std::env::var_os("ORLA_DATA_DIR").is_some();
    let dir = if test { own() } else { app.path().download_dir().unwrap_or_else(|_| own()) };
    let _ = std::fs::create_dir_all(&dir);
    dir
}

/// "foto.png" -> "foto (2).png" se já existir.
fn free_path(dir: &std::path::Path, name: &str, taken: impl Fn(&std::path::Path) -> bool) -> PathBuf {
    let p = std::path::Path::new(name);
    let stem = p.file_stem().and_then(|s| s.to_str()).unwrap_or("download");
    let ext = p.extension().and_then(|s| s.to_str()).map(|e| format!(".{e}")).unwrap_or_default();
    (1..)
        .map(|i| dir.join(if i == 1 { name.to_string() } else { format!("{stem} ({i}){ext}") }))
        .find(|p| !p.exists() && !taken(p))
        .unwrap()
}

// ---------- Janela e abas ----------

fn layout(app: &AppHandle) {
    let Some(win) = app.get_window("main") else { return };
    let Ok(size) = win.inner_size() else { return };
    if size.width == 0 || size.height == 0 {
        return; // minimizada
    }
    let size = size.to_logical::<f64>(win.scale_factor().unwrap_or(1.0));
    let (active, panel, x, y, tabs) = {
        let s = lock!(app, Shared);
        let (x, y) = if s.fullscreen {
            (0.0, 0.0)
        } else {
            (if s.sidebar { SIDEBAR } else { 0.0 }, TOOLBAR + if s.tabs.len() > 1 { TABS } else { 0.0 })
        };
        (s.active, s.panel, x, y, s.tabs.iter().map(|t| t.id).collect::<Vec<_>>())
    };
    if let Some(ui) = app.get_webview("ui") {
        let _ = ui.set_position(LogicalPosition::new(0.0, 0.0));
        let _ = ui.set_size(size);
    }
    for id in tabs {
        let Some(wv) = view(app, id) else { continue };
        if Some(id) == active && !panel {
            let _ = wv.set_position(LogicalPosition::new(x, y));
            let _ = wv.set_size(LogicalSize::new((size.width - x).max(1.0), (size.height - y).max(1.0)));
            let _ = wv.show();
        } else {
            let _ = wv.hide();
        }
    }
}

/// Base comum de tudo que mostra sites. Todas precisam das mesmas opções de motor.
fn site_builder(app: &AppHandle, label: &str, url: Url) -> WebviewBuilder<tauri::Wry> {
    WebviewBuilder::new(label, WebviewUrl::External(url))
        .data_directory(library::data_dir(app).join("profile"))
        // O padrão do Tauri desliga o SmartScreen (sites falsos e downloads perigosos). Aqui ele fica ligado.
        .additional_browser_args("--disable-features=msWebOOUI,msPdfOOUI")
        .browser_extensions_enabled(true)
        .zoom_hotkeys_enabled(true)
        .disable_drag_drop_handler()
}

/// Cria a webview de uma aba. Não chame direto na thread principal depois de iniciado.
/// `env`: a aba foi pedida por uma página e nasce em branco; é o motor que a leva ao endereço.
fn create_view(app: &AppHandle, id: u32, url: Url, env: Option<engine::Env>) -> R<()> {
    let private = {
        let mut s = lock!(app, Shared);
        let Some(t) = s.tabs.iter_mut().find(|t| t.id == id) else { return Ok(()) };
        if t.live {
            return Ok(());
        }
        (t.live, t.loading, t.url) = (true, true, url.to_string());
        t.private
    };
    let url = if env.is_some() { Url::parse("about:blank").unwrap() } else { study::local(&url, private).unwrap_or(url) };
    let win = app.get_window("main").ok_or("sem janela")?;
    let (h1, h2, h3, h5) = (app.clone(), app.clone(), app.clone(), app.clone());
    let b = site_builder(app, &format!("tab-{id}"), url)
        .incognito(private)
        .on_navigation(move |u| {
            // PDF do computador arrastado para a página ou aberto por link.
            if let Some(reader) = study::local(u, private) {
                if let Some(wv) = view(&h1, id) {
                    tauri::async_runtime::spawn(async move { drop(wv.navigate(reader)) });
                }
                return false;
            }
            update(&h1, id, |t| (t.blocked, t.loading) = (0, true));
            true
        })
        .on_page_load(move |wv, p| {
            let done = matches!(p.event(), PageLoadEvent::Finished);
            update(&h2, id, |t| t.loading = !done);
            if !done || !is_web(p.url()) {
                return;
            }
            update(&h2, id, |t| t.waiting = false);
            let pdf = study::original(p.url().as_str());
            if !private {
                let real = pdf.as_deref().unwrap_or(p.url().as_str());
                if real.starts_with("http") {
                    lock!(h2, Lib).visit(real);
                    DIRTY.store(true, Ordering::Relaxed);
                }
            }
            if pdf.is_none() {
                study::on_loaded(&h2, &wv, p.url());
                if !private {
                    find_photo(&h2, wv, p.url());
                }
            }
        })
        .on_document_title_changed(move |_, title| {
            if let Some(t) = tab(&h3, id).filter(|t| !t.private) {
                if let Some(v) = lock!(h3, Lib).history.iter_mut().find(|v| v.url == t.url) {
                    v.title = title.clone();
                }
            }
            update(&h3, id, |t| t.title = title);
        })
        .on_download(move |_, ev| on_download(&h5, "main", Some(id), ev))
        .on_new_window(move |_, features| {
            // Janelinhas com tamanho (como a de "Entrar com o Google") precisam continuar ligadas à página.
            // As outras viram abas em `engine::attach_popups`.
            if features.size().is_some() { NewWindowResponse::Allow } else { NewWindowResponse::Deny }
        });
    let b = match env {
        Some(env) => engine::with_env(b, env),
        None => b,
    };
    // Nasce no lugar certo: `layout` acerta o tamanho logo em seguida.
    let wv = win
        .add_child(b, LogicalPosition::new(0.0, TOOLBAR + TABS), LogicalSize::new(800.0, 600.0))
        .map_err(text_err)?;
    engine::attach_keys(&wv, app.clone());
    engine::attach_tab(&wv, app.clone(), id);
    if !private {
        engine::offer_passwords(&wv);
    }
    engine::attach_pdf(&wv, app.clone());
    engine::attach_popups(&wv, app.clone(), private);
    engine::attach_downloads(&wv, app.clone());
    blocker::attach(&wv, app.clone(), id);
    layout(app);
    Ok(())
}

/// Aba que uma página pediu. Ainda em branco: quem chama entrega a aba ao motor.
fn open_popup(app: &AppHandle, url: &str, private: bool, env: engine::Env) -> R<u32> {
    let blank = Url::parse("about:blank").unwrap();
    let u = Url::parse(url).unwrap_or(blank);
    let id = open_tab(app, Some(u.clone()), private, false)?;
    create_view(app, id, u, Some(env))?;
    update(app, id, |t| t.waiting = true);
    Ok(id)
}

fn open_tab(app: &AppHandle, url: Option<Url>, private: bool, select: bool) -> R<u32> {
    let home = lock!(app, Conf).home.clone();
    let url = url.or_else(|| Url::parse(&home).ok().filter(|_| !private));
    let id = {
        let mut s = lock!(app, Shared);
        s.next += 1;
        let id = s.next;
        let t = Tab {
            id,
            title: String::new(),
            url: url.map(String::from).unwrap_or_default(),
            loading: false,
            blocked: 0,
            icon: None,
            private,
            back: false,
            forward: false,
            zoom: 1.0,
            pdf: false,
            ink: false,
            logins: 0,
            waiting: false,
            live: false,
        };
        // Aba nova entra ao lado da atual.
        let at = s.tabs.iter().position(|t| Some(t.id) == s.active).map_or(s.tabs.len(), |i| i + 1);
        s.tabs.insert(at, t);
        id
    };
    if select {
        select_tab(app, id);
    } else {
        emit(app);
    }
    Ok(id)
}

fn select_tab(app: &AppHandle, id: u32) {
    let t = {
        let mut s = lock!(app, Shared);
        let Some(t) = s.tabs.iter().find(|t| t.id == id).cloned() else { return };
        s.active = Some(id);
        s.panel = false;
        t
    };
    if !t.live {
        if let Ok(u) = Url::parse(&t.url) {
            if let Err(e) = create_view(app, id, u, None) {
                eprintln!("Orla: não consegui abrir a aba: {e}");
            }
        }
    }
    layout(app);
    emit(app);
    match view(app, id) {
        Some(wv) => drop(wv.set_focus()),
        None => ask_ui(app, "start"),
    }
    DIRTY.store(true, Ordering::Relaxed);
}

/// Abre na aba atual se ela estiver vazia; senão, em outra.
fn open_file(app: &AppHandle, u: Url) -> R<()> {
    if active_tab(app).is_some_and(|t| t.url.is_empty()) { navigate(app, u) } else { open_tab(app, Some(u), false, true).map(drop) }
}

fn navigate(app: &AppHandle, url: Url) -> R<()> {
    let Some(t) = active_tab(app) else {
        return open_tab(app, Some(url), false, true).map(drop);
    };
    lock!(app, Shared).panel = false;
    let url = if view(app, t.id).is_some() { study::local(&url, t.private).unwrap_or(url) } else { url };
    match view(app, t.id) {
        Some(wv) => wv.navigate(url).map_err(text_err)?,
        None => create_view(app, t.id, url, None)?,
    }
    layout(app);
    emit(app);
    if let Some(wv) = view(app, t.id) {
        let _ = wv.set_focus();
    }
    Ok(())
}

fn close_tab(app: &AppHandle, id: u32) {
    let next = {
        let mut s = lock!(app, Shared);
        let Some(i) = s.tabs.iter().position(|t| t.id == id) else { return };
        let t = s.tabs.remove(i);
        if !t.private && !t.waiting && !t.url.is_empty() {
            s.closed.push(t.url);
        }
        if s.active == Some(id) {
            s.active = None;
            s.tabs.get(i.min(s.tabs.len().saturating_sub(1))).map(|t| t.id)
        } else {
            None
        }
    };
    if let Some(wv) = view(app, id) {
        if downloading(app, id) {
            let _ = wv.hide();
            // Para o som e o resto da página. Bem no começo, sair da página ainda cancelaria o download.
            if lock!(app, Shared).downloads.iter().any(|d| d.tab == Some(id) && d.got > 0) {
                let _ = wv.navigate(Url::parse("about:blank").unwrap());
            }
        } else {
            let _ = wv.close();
        }
    }
    match next {
        Some(n) => select_tab(app, n),
        None if lock!(app, Shared).tabs.is_empty() => drop(open_tab(app, None, false, true)),
        None => {
            layout(app);
            emit(app);
        }
    }
    DIRTY.store(true, Ordering::Relaxed);
}

fn step_tab(app: &AppHandle, delta: isize) {
    let id = {
        let s = lock!(app, Shared);
        let n = s.tabs.len() as isize;
        let Some(cur) = s.tabs.iter().position(|t| Some(t.id) == s.active) else { return };
        s.tabs[(cur as isize + delta).rem_euclid(n) as usize].id
    };
    select_tab(app, id);
}

fn set_zoom(app: &AppHandle, f: impl Fn(f64) -> f64) {
    if let (Some(t), Some(wv)) = (active_tab(app), active_view(app)) {
        if t.pdf {
            // No leitor, o zoom é o do papel; "normal" ajusta à largura.
            let d = if f(1.0) == f(2.0) { 0.0 } else { f(1.0) - 1.0 };
            let _ = study::pdf(&wv, &format!("zoom({d})"));
            return;
        }
        let z = f(t.zoom).clamp(0.3, 4.0);
        let _ = wv.set_zoom(z);
        update(app, t.id, |t| t.zoom = z);
    }
}

fn set_panel(app: &AppHandle, open: bool) {
    lock!(app, Shared).panel = open;
    layout(app);
    emit(app);
}

fn set_sidebar(app: &AppHandle, open: bool) {
    lock!(app, Shared).sidebar = open;
    layout(app);
    emit(app);
}

/// Atalho de teclado -> ação. `vk` é o código de tecla do Windows.
fn shortcut(vk: u32, ctrl: bool, shift: bool, alt: bool) -> Option<&'static str> {
    const TAB_N: [&str; 9] = ["tab-1", "tab-2", "tab-3", "tab-4", "tab-5", "tab-6", "tab-7", "tab-8", "tab-last"];
    if alt {
        // Ctrl+Alt é o AltGr de vários teclados: não capturar.
        return match vk {
            0x25 if !ctrl => Some("back"),
            0x27 if !ctrl => Some("forward"),
            _ => None,
        };
    }
    if vk == 0x74 {
        return Some("reload");
    }
    if !ctrl {
        return None;
    }
    let key = char::from_u32(vk).unwrap_or(' ');
    Some(match (key, shift) {
        ('T', false) => "new-tab",
        ('T', true) => "reopen",
        ('N', true) => "new-private",
        ('O', false) => "open-pdf",
        ('E', true) => "ink",
        ('W', _) => "close-tab",
        ('L', false) => "address",
        ('R', _) => "reload",
        ('D', false) => "bookmark",
        ('D', true) => "reading",
        ('B', true) => "show-bookmarks",
        ('H', false) => "show-history",
        ('J', false) => "show-downloads",
        ('S', false) => "save-page",
        ('P', false) => "print",
        ('\t', false) => "next-tab",
        ('\t', true) => "prev-tab",
        ('1'..='9', false) => TAB_N[vk as usize - '1' as usize],
        ('0', false) | ('\u{60}', false) => "zoom-reset",
        ('\u{bb}', _) | ('\u{6b}', _) => "zoom-in",
        ('\u{bd}', _) | ('\u{6d}', _) => "zoom-out",
        ('\u{bc}', _) => "settings",
        _ => return None,
    })
}

pub(crate) fn dispatch(app: &AppHandle, action: &str) {
    let (h, a) = (app.clone(), action.to_string());
    tauri::async_runtime::spawn(async move {
        if let Err(e) = run_action(&h, &a) {
            let _ = h.emit_to("ui", "toast", e);
        }
    });
}

fn run_action(app: &AppHandle, action: &str) -> R<()> {
    let page = || active_tab(app).filter(|t| t.url.starts_with("http") || t.pdf).ok_or("Abra um site primeiro.".to_string());
    match action {
        "new-tab" => drop(open_tab(app, None, false, true)?),
        "new-private" => drop(open_tab(app, None, true, true)?),
        "close-tab" => {
            if let Some(t) = active_tab(app) {
                close_tab(app, t.id)
            }
        }
        "reopen" => {
            let url = lock!(app, Shared).closed.pop();
            if let Some(u) = url.and_then(|u| Url::parse(&u).ok()) {
                open_tab(app, Some(u), false, true)?;
            }
        }
        "next-tab" => step_tab(app, 1),
        "prev-tab" => step_tab(app, -1),
        "tab-last" => {
            let id = lock!(app, Shared).tabs.last().map(|t| t.id);
            id.into_iter().for_each(|i| select_tab(app, i));
        }
        "back" | "forward" => {
            if let Some(wv) = active_view(app) {
                engine::go(&wv, action == "back");
            }
        }
        "reload" => active_view(app).map_or(Ok(()), |w| w.reload()).map_err(text_err)?,
        "stop" => active_view(app).map_or(Ok(()), |w| w.eval("window.stop()")).map_err(text_err)?,
        "zoom-in" => set_zoom(app, |z| z + 0.1),
        "zoom-out" => set_zoom(app, |z| z - 0.1),
        "zoom-reset" => set_zoom(app, |_| 1.0),
        "ink" => {
            page()?;
            active_view(app).map_or(Ok(()), |w| study::toggle(app, &w))?
        }
        "open-pdf" => {
            let picked = app.dialog().file().add_filter("PDF", &["pdf"]).blocking_pick_files();
            for f in picked.into_iter().flatten() {
                let u = Url::from_file_path(f.into_path().map_err(text_err)?).map_err(|_| "caminho inválido")?;
                open_file(app, u)?;
            }
        }
        "print" => {
            if page()?.pdf {
                return active_view(app).map_or(Ok(()), |w| study::pdf(&w, "print()"));
            }
            active_view(app).map_or(Ok(()), |w| w.print()).map_err(text_err)?
        }
        "save-page" => {
            if page()?.pdf {
                return active_view(app).map_or(Ok(()), |w| study::pdf(&w, "save()"));
            }
            active_view(app).iter().for_each(engine::save_page);
        }
        "install-app" => install_app(app, page()?)?,
        "reading" => {
            let t = page()?;
            if !t.url.starts_with("http") {
                return Err("Só dá para guardar sites.".into());
            }
            {
                let mut l = lock!(app, Lib);
                if l.reading.iter().any(|r| r.url == t.url) {
                    return Err("Já está na Lista de Leitura.".into());
                }
                l.reading.insert(0, library::Visit { url: t.url, title: t.title, visits: 0, last: library::now() });
            }
            library_changed(app)?;
            let _ = app.emit_to("ui", "toast", "Adicionado à Lista de Leitura");
        }
        "settings" => {
            let open = !lock!(app, Shared).panel;
            set_panel(app, open);
            if open {
                ask_ui(app, "settings");
            }
        }
        "address" => ask_ui(app, "address"),
        "google-account" => {
            let u = Url::parse("https://accounts.google.com/ServiceLogin?continue=https%3A%2F%2Fmyaccount.google.com%2F").unwrap();
            open_tab(app, Some(u), false, true)?;
        }
        "google-logout" => {
            save_conf(app, |c| c.photo.clear())?;
            open_tab(app, Url::parse("https://accounts.google.com/Logout").ok(), false, true)?;
        }
        "show-bookmarks" | "show-history" | "show-downloads" | "show-reading" | "show-extensions" | "bookmark" => {
            if action == "bookmark" && !page()?.url.starts_with("http") {
                return Err("Só dá para favoritar sites.".into());
            }
            set_sidebar(app, true);
            ask_ui(app, action);
        }
        _ => {
            if let Some(i) = action.strip_prefix("login-").and_then(|n| n.parse().ok()) {
                return active_view(app).map_or(Ok(()), |w| passwords::fill(app, &w, i));
            }
            if let Some(i) = action.strip_prefix("tab-").and_then(|n| n.parse::<usize>().ok()) {
                let id = lock!(app, Shared).tabs.get(i - 1).map(|t| t.id);
                id.into_iter().for_each(|i| select_tab(app, i));
            }
        }
    }
    Ok(())
}

// ---------- Conta Google: só a foto, lida das páginas do próprio Google ----------

fn find_photo(app: &AppHandle, wv: Webview, url: &Url) {
    if url.scheme() != "https" || !matches!(url.host_str(), Some("myaccount.google.com" | "www.google.com")) {
        return;
    }
    const JS: &str = r#"(() => {
        const i = document.querySelector('a[href*="accounts.google.com/SignOutOptions"] img, a[aria-label*="Conta do Google"] img, a[aria-label*="Google Account"] img');
        return i ? (i.currentSrc || i.src) : "";
    })()"#;
    let app = app.clone();
    std::thread::spawn(move || {
        for wait in [300, 1500, 3500] {
            std::thread::sleep(std::time::Duration::from_millis(wait));
            let h = app.clone();
            let _ = wv.eval_with_callback(JS, move |json| {
                let src: String = serde_json::from_str(&json).unwrap_or_default();
                if !src.starts_with(settings::PHOTO_HOST) || src.len() > 600 {
                    return;
                }
                let photo = format!("{}=s96-c", src.split('=').next().unwrap_or(&src));
                if lock!(h, Conf).photo != photo {
                    let _ = save_conf(&h, |c| c.photo = photo);
                }
            });
        }
    });
}

fn save_conf(app: &AppHandle, f: impl FnOnce(&mut Settings)) -> R<Settings> {
    let c = {
        let mut c = lock!(app, Conf);
        f(&mut c);
        *c = c.clone().sanitized();
        c.clone()
    };
    library::write(app, "settings.json", &c)?;
    blocker::configure(c.block_trackers, c.send_gpc, c.strict_tracking);
    let _ = app.emit_to("ui", "settings", &c);
    Ok(c)
}

// ---------- Sites como app ----------

fn install_app(app: &AppHandle, t: Tab) -> R<()> {
    use base64::Engine as _;
    let u = Url::parse(&t.url).map_err(text_err)?;
    let host = library::host(&t.url);
    let icon = t.icon.as_deref().and_then(|i| i.split_once("base64,")).and_then(|(_, b)| {
        let png = base64::engine::general_purpose::STANDARD.decode(b).ok()?;
        let dir = library::data_dir(app).join("icons");
        std::fs::create_dir_all(&dir).ok()?;
        let f = dir.join(format!("{}.ico", apps::safe_name(&host)));
        apps::write_ico(&png, &f).ok()?;
        Some(f)
    });
    let folders: Vec<PathBuf> = [
        app.path().desktop_dir().ok(),
        app.path().data_dir().ok().map(|d| d.join("Microsoft/Windows/Start Menu/Programs")),
    ]
    .into_iter()
    .flatten()
    .filter(|d| d.is_dir())
    .collect();
    let exe = std::env::current_exe().map_err(text_err)?;
    let name = if t.title.trim().is_empty() { host } else { t.title };
    apps::shortcut(&exe, u.as_str(), icon.as_deref(), &name, &folders)?;
    let _ = app.emit_to("ui", "toast", "Pronto: o site está na Área de Trabalho e no menu Iniciar");
    Ok(())
}

fn open_app_window(app: &AppHandle, url: Url) -> R<()> {
    let n = {
        let mut s = lock!(app, Shared);
        s.next += 1;
        s.next
    };
    let win = WindowBuilder::new(app, format!("app-{n}"))
        .title(library::host(url.as_str()))
        .inner_size(1100.0, 760.0)
        .build()
        .map_err(text_err)?;
    let size = win.inner_size().map_err(text_err)?;
    let (w, d) = (win.clone(), app.clone());
    let k = app.clone();
    let b = site_builder(app, &format!("app-view-{n}"), url)
        .auto_resize()
        .on_page_load(move |wv, p| {
            if matches!(p.event(), PageLoadEvent::Finished) && is_web(p.url()) && study::original(p.url().as_str()).is_none() {
                study::on_loaded(&k, &wv, p.url());
            }
        })
        .on_document_title_changed(move |_, t| drop(w.set_title(&t)))
        .on_download(move |w, ev| on_download(&d, w.window().label(), None, ev))
        .on_new_window(|_, f| if f.size().is_some() { NewWindowResponse::Allow } else { NewWindowResponse::Deny });
    let wv = win.add_child(b, LogicalPosition::new(0.0, 0.0), size).map_err(text_err)?;
    blocker::attach(&wv, app.clone(), 0);
    engine::attach_ink_key(&wv, app.clone());
    engine::attach_popups(&wv, app.clone(), false);
    engine::attach_downloads(&wv, app.clone());
    engine::attach_pdf(&wv, app.clone());
    Ok(())
}

// ---------- Início ----------

enum Launch {
    App(Url),
    Open(Url),
    Normal,
}

fn launch(args: &[String]) -> Launch {
    let web = |s: &str| Url::parse(s).ok().filter(is_web);
    for a in args.iter().skip(1) {
        if let Some(u) = a.strip_prefix("--app=").and_then(web) {
            return Launch::App(u);
        }
        if let Some(u) = web(a) {
            return Launch::Open(u);
        }
        // Dois cliques num PDF ou numa página salva.
        let p = PathBuf::from(a);
        let page = p.extension().is_some_and(|e| e.eq_ignore_ascii_case("html") || e.eq_ignore_ascii_case("htm"));
        if (page || study::is_pdf_path(&p)) && p.is_absolute() {
            if let Ok(u) = Url::from_file_path(p) {
                return Launch::Open(u);
            }
        }
    }
    Launch::Normal
}

fn start(app: &AppHandle, args: &[String]) -> R<()> {
    match launch(args) {
        Launch::App(u) => open_app_window(app, u),
        l => {
            ensure_main(app, true)?;
            if let Launch::Open(u) = l {
                return open_file(app, u);
            }
            Ok(())
        }
    }
}

fn ensure_main(app: &AppHandle, front: bool) -> R<()> {
    if let Some(w) = app.get_window("main") {
        if !front {
            return Ok(());
        }
        let _ = w.unminimize();
        let _ = w.set_focus();
        return Ok(());
    }
    let win = WindowBuilder::new(app, "main")
        .title("Orla")
        .inner_size(1280.0, 820.0)
        .min_inner_size(720.0, 480.0)
        .center()
        .decorations(false)
        .shadow(true)
        .build()
        .map_err(text_err)?;
    let size = win.inner_size().map_err(text_err)?;
    let ui = win
        .add_child(
            WebviewBuilder::new("ui", WebviewUrl::App("index.html".into()))
                .data_directory(library::data_dir(app).join("ui"))
                .disable_drag_drop_handler(),
            LogicalPosition::new(0.0, 0.0),
            size,
        )
        .map_err(text_err)?;
    engine::attach_keys(&ui, app.clone());

    let blank = Url::parse("about:blank").unwrap();
    let keeper = win
        .add_child(site_builder(app, "keeper", blank), LogicalPosition::new(0.0, 0.0), LogicalSize::new(1.0, 1.0))
        .map_err(text_err)?;
    let _ = keeper.hide();
    blocker::apply_strict(&keeper);

    let h = app.clone();
    win.on_window_event(move |e| match e {
        WindowEvent::Moved(_) => commands::card_place(&h, "main", None),
        WindowEvent::Resized(_) | WindowEvent::ScaleFactorChanged { .. } => {
            layout(&h);
            commands::card_place(&h, "main", None);
            let max = h.get_window("main").is_some_and(|w| w.is_maximized().unwrap_or(false));
            let _ = h.emit_to("ui", "maximized", max);
        }
        WindowEvent::CloseRequested { api, .. } => {
            let busy = lock!(h, Shared).downloads.iter().any(|d| d.state == "active" && d.win == "main");
            if busy && !LEAVE.swap(false, Ordering::Relaxed) {
                api.prevent_close();
                ask_leave(&h);
                return;
            }
            save_all(&h);
            for m in ["menu", "aviso-main"].iter().filter_map(|l| h.get_window(l)) {
                let _ = m.close();
            }
            let mut s = lock!(h, Shared);
            (s.tabs, s.active, s.panel, s.sidebar, s.fullscreen) = (vec![], None, false, false, false);
        }
        _ => {}
    });

    let old = lock!(app, Conf).restore.then(|| library::read::<Session>(app, "session.json")).flatten().unwrap_or_default();
    let ids: Vec<u32> = old
        .tabs
        .into_iter()
        .filter_map(|(url, title)| {
            let id = open_tab(app, Some(Url::parse(&url).ok()?), false, false).ok()?;
            let icon = lock!(app, Lib).icon(&url).cloned();
            let mut s = lock!(app, Shared);
            // Sem aba ativa, open_tab põe no fim: a ordem é mantida.
            let t = s.tabs.last_mut()?;
            (t.title, t.icon) = (title, icon);
            Some(id)
        })
        .collect();
    match ids.get(old.active).or(ids.first()) {
        Some(&id) => select_tab(app, id),
        None => drop(open_tab(app, None, false, true)?),
    }
    Ok(())
}

fn ask_leave(app: &AppHandle) {
    use tauri_plugin_dialog::{MessageDialogButtons, MessageDialogKind};
    let (Some(win), h) = (app.get_window("main"), app.clone()) else { return };
    app.dialog()
        .message("Se você fechar o Orla agora, o download em andamento é cancelado.")
        .title("Download em andamento")
        .kind(MessageDialogKind::Warning)
        .buttons(MessageDialogButtons::OkCancelCustom("Fechar mesmo assim".into(), "Continuar baixando".into()))
        .parent(&win)
        .show(move |yes| {
            if yes {
                LEAVE.store(true, Ordering::Relaxed);
                if let Some(w) = h.get_window("main") {
                    let _ = w.close();
                }
            }
        });
}

fn save_all(app: &AppHandle) {
    DIRTY.store(false, Ordering::Relaxed);
    let _ = library::write(app, "library.json", &*lock!(app, Lib));
    let session = {
        let s = lock!(app, Shared);
        if s.tabs.is_empty() {
            return; // janela principal já fechada: a sessão foi salva antes
        }
        let keep: Vec<&Tab> = s.tabs.iter().filter(|t| !t.private && (t.url.starts_with("http") || t.pdf || t.url.starts_with("file:"))).collect();
        Session {
            active: keep.iter().position(|t| Some(t.id) == s.active).unwrap_or(0),
            tabs: keep.iter().map(|t| (t.url.clone(), t.title.clone())).collect(),
        }
    };
    let _ = library::write(app, "session.json", &session);
}

fn main() {
    let mut app = tauri::Builder::default();
    // Testes usam outra pasta de dados e podem rodar junto com o Orla da pessoa.
    if !(cfg!(debug_assertions) && std::env::var_os("ORLA_DATA_DIR").is_some()) {
        app = app.plugin(tauri_plugin_single_instance::init(|app, args, _| {
            let app = app.clone();
            tauri::async_runtime::spawn(async move {
                let _ = start(&app, &args);
            });
        }));
    }
    app.plugin(tauri_plugin_dialog::init())
        .register_asynchronous_uri_scheme_protocol(study::SCHEME, |ctx, req, res| {
            study::serve(ctx.app_handle(), ctx.webview_label(), req, move |r| res.respond(r))
        })
        .manage::<Shared>(Mutex::default())
        .invoke_handler(tauri::generate_handler![
            commands::ui_ready, commands::action, commands::tab_new, commands::tab_close, commands::tab_select,
            commands::tab_move, commands::go, commands::suggest, commands::menu, commands::menu_get, commands::menu_show, commands::menu_hide,
            commands::sidebar, commands::panel,
            commands::library_get, commands::history_get, commands::history_delete, commands::history_clear,
            commands::bookmark_save, commands::bookmark_delete, commands::bookmark_move, commands::folder_add,
            commands::folder_rename, commands::folder_delete, commands::reading_delete, commands::downloads_get,
            commands::download_open, commands::downloads_clear, commands::settings_set, commands::import_brave,
            commands::clear_sites, commands::pick_photo, commands::ext_list, commands::ext_store, commands::ext_folder,
            commands::ext_install, commands::ext_cancel, commands::ext_toggle, commands::ext_remove,
            commands::ext_open, commands::pass_list, commands::pass_import, commands::pass_delete, commands::pass_copy,
            commands::pass_forget_file, commands::default_get, commands::default_set, commands::card_get,
            commands::card_show, commands::card_hide, commands::download_cancel
        ])
        .setup(|app| {
            let h = app.handle();
            blocker::init(h);
            study::init(h);
            passwords::init(h);
            {
                let mut s = lock!(h, Shared);
                s.downloads = library::read::<Vec<Download>>(h, "downloads.json").unwrap_or_default();
                for d in s.downloads.iter_mut().filter(|d| d.state == "active") {
                    d.state = "failed".into(); // o Orla foi fechado no meio
                }
                s.next = s.downloads.iter().map(|d| d.id).max().unwrap_or(0);
            }
            let conf = library::read::<Settings>(h, "settings.json").unwrap_or_default().sanitized();
            blocker::configure(conf.block_trackers, conf.send_gpc, conf.strict_tracking);
            h.manage::<Conf>(Mutex::new(conf));

            // Primeira vez (ou versão antiga, sem ícones nem datas): traz os dados do Brave.
            let mut lib = Library::load(h);
            let isolated = cfg!(debug_assertions) && std::env::var_os("ORLA_DATA_DIR").is_some();
            if lib.version < 2 {
                lib.version = 2;
                if library::brave_available() && !isolated {
                    let _ = library::import_brave(&mut lib);
                }
                let _ = library::write(h, "library.json", &lib);
            }
            h.manage::<Lib>(Mutex::new(lib));

            let args: Vec<String> = std::env::args().collect();
            start(h, &args)?;

            // Guarda histórico e abas de tempos em tempos, caso o PC desligue de repente.
            let h = h.clone();
            std::thread::spawn(move || loop {
                std::thread::sleep(std::time::Duration::from_secs(10));
                if DIRTY.load(Ordering::Relaxed) {
                    save_all(&h);
                }
            });
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("erro ao iniciar o Orla")
        .run(|app, event| {
            if let tauri::RunEvent::Exit = event {
                save_all(app);
            }
        });
}

/// Comandos chamados pela interface. Todos passam por `guard`.
mod commands {
    use super::*;

    /// Só a webview da interface pode chamar comandos. Sites e extensões, não.
    fn guard(wv: &Webview) -> R<()> {
        (wv.label() == "ui").then_some(()).ok_or("negado".into())
    }

    #[derive(Serialize)]
    pub struct Boot {
        state: Snapshot,
        settings: Settings,
        version: String,
    }

    #[tauri::command]
    pub async fn ui_ready(webview: Webview, app: AppHandle) -> R<Boot> {
        guard(&webview)?;
        // A interface pode carregar antes de a primeira aba existir.
        for _ in 0..150 {
            if active_tab(&app).is_some() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        Ok(Boot { state: snapshot(&app), settings: lock!(app, Conf).clone(), version: app.package_info().version.to_string() })
    }

    #[tauri::command]
    pub async fn action(webview: Webview, app: AppHandle, name: String) -> R<()> {
        guard(&webview).or_else(|_| guard_menu(&webview))?;
        let r = run_action(&app, &name);
        if let (Err(e), "menu") = (&r, webview.label()) {
            let _ = app.emit_to("ui", "toast", e.clone()); // o menu já fechou: avisa na barra
        }
        r
    }

    #[tauri::command]
    pub async fn tab_new(webview: Webview, app: AppHandle, url: String) -> R<()> {
        guard(&webview)?;
        let u = Url::parse(&url).ok().filter(is_web).ok_or("endereço inválido")?;
        open_tab(&app, Some(u), false, true).map(drop)
    }

    #[tauri::command]
    pub async fn tab_close(webview: Webview, app: AppHandle, id: u32) -> R<()> {
        guard(&webview)?;
        close_tab(&app, id);
        Ok(())
    }

    #[tauri::command]
    pub async fn tab_select(webview: Webview, app: AppHandle, id: u32) -> R<()> {
        guard(&webview)?;
        select_tab(&app, id);
        Ok(())
    }

    #[tauri::command]
    pub async fn tab_move(webview: Webview, app: AppHandle, id: u32, to: usize) -> R<()> {
        guard(&webview)?;
        {
            let mut s = lock!(app, Shared);
            if let Some(i) = s.tabs.iter().position(|t| t.id == id) {
                let t = s.tabs.remove(i);
                let to = to.min(s.tabs.len());
                s.tabs.insert(to, t);
            }
        }
        emit(&app);
        Ok(())
    }

    #[tauri::command]
    pub async fn go(webview: Webview, app: AppHandle, input: String) -> R<()> {
        guard(&webview)?;
        let search = lock!(app, Conf).search_prefix();
        resolve_input(&input, search).map_or(Ok(()), |u| navigate(&app, u))
    }

    #[tauri::command]
    pub async fn suggest(webview: Webview, app: AppHandle, input: String) -> R<Option<String>> {
        guard(&webview)?;
        Ok(library::complete(&lock!(app, Lib), &input))
    }

    #[tauri::command]
    pub async fn sidebar(webview: Webview, app: AppHandle, open: bool) -> R<()> {
        guard(&webview)?;
        set_sidebar(&app, open);
        Ok(())
    }

    #[tauri::command]
    pub async fn panel(webview: Webview, app: AppHandle, open: bool) -> R<()> {
        guard(&webview)?;
        set_panel(&app, open);
        Ok(())
    }

    /// Abre o menu numa janelinha própria, que aparece por cima da página.
    #[tauri::command]
    pub async fn menu(webview: Webview, app: AppHandle, kind: String, x: f64, y: f64) -> R<()> {
        guard(&webview)?;
        {
            let mut s = lock!(app, Shared);
            // Clicar no botão com o menu aberto já o fechou: não reabrir.
            if s.menu_closed.take().is_some_and(|t| t.elapsed().as_millis() < 250) {
                return Ok(());
            }
            s.menu = (kind, x, y);
        }
        if let Some(m) = app.get_webview("menu") {
            return m.eval("window.go?.()").map_err(text_err);
        }
        let main = app.get_window("main").ok_or("sem janela")?;
        let win = WindowBuilder::new(&app, "menu")
            .owner(&main)
            .map_err(text_err)?
            .title("Menu do Orla")
            .inner_size(MENU, 400.0)
            .decorations(false)
            .transparent(true)
            .shadow(false)
            .resizable(false)
            .skip_taskbar(true)
            .visible(false)
            .build()
            .map_err(text_err)?;
        let h = app.clone();
        win.on_window_event(move |e| {
            // O aviso também vem quando o foco só passa da janelinha para o conteúdo dela.
            if let WindowEvent::Focused(false) = e {
                let h = h.clone();
                std::thread::spawn(move || {
                    std::thread::sleep(std::time::Duration::from_millis(40));
                    if h.get_window("menu").is_some_and(|w| !engine::in_front(&w)) {
                        hide_menu(&h);
                    }
                });
            }
        });
        let b = WebviewBuilder::new("menu", WebviewUrl::App("menu.html".into()))
            .data_directory(library::data_dir(&app).join("ui"))
            .transparent(true)
            .auto_resize()
            .disable_drag_drop_handler();
        win.add_child(b, LogicalPosition::new(0.0, 0.0), LogicalSize::new(MENU, 400.0)).map(drop).map_err(text_err)
    }

    /// Largura da janelinha do menu, com 16 de folga de cada lado para a sombra.
    const MENU: f64 = 322.0;

    fn hide_menu(app: &AppHandle) {
        if let Some(w) = app.get_window("menu").filter(|w| w.is_visible().unwrap_or(false)) {
            let _ = w.hide();
            lock!(app, Shared).menu_closed = Some(std::time::Instant::now());
        }
    }

    fn guard_menu(wv: &Webview) -> R<()> {
        (wv.label() == "menu").then_some(()).ok_or("negado".into())
    }

    #[derive(Serialize)]
    pub struct Item {
        id: String,
        text: String,
        keys: String,
        on: bool,
    }

    #[derive(Serialize)]
    pub struct Menu {
        items: Vec<Option<Item>>,
        dark: Option<bool>,
    }

    #[tauri::command]
    pub async fn menu_get(webview: Webview, app: AppHandle) -> R<Menu> {
        guard_menu(&webview)?;
        let item = |id: &str, text: &str, keys: &str, on| Some(Item { id: id.into(), text: text.into(), keys: keys.into(), on });
        let kind = lock!(app, Shared).menu.0.clone();
        let reopen = !lock!(app, Shared).closed.is_empty();
        let cur = active_tab(&app);
        let web = cur.as_ref().is_some_and(|t| t.url.starts_with("http"));
        let pdf = cur.as_ref().is_some_and(|t| t.pdf);
        let page = web || pdf;
        let zoom = if pdf { "Ajustar".to_string() } else { format!("{}%", (cur.as_ref().map_or(1.0, |t| t.zoom) * 100.0).round()) };
        let items = if kind == "logins" {
            let url = cur.map(|t| t.url).unwrap_or_default();
            passwords::for_page(&url)
                .iter()
                .map(|e| {
                    let site = library::host(&e.site);
                    let other = if site == library::host(&url) { "" } else { site.as_str() };
                    item(&format!("login-{}", e.id), if e.user.is_empty() { "Só a senha" } else { &e.user }, other, true)
                })
                .collect()
        } else if kind == "account" {
            vec![item("google-account", "Minha conta Google", "", true), item("google-logout", "Sair da conta", "", true)]
        } else {
            vec![
                item("new-tab", "Nova aba", "Ctrl+T", true),
                item("new-private", "Nova aba privada", "Ctrl+Shift+N", true),
                item("reopen", "Reabrir aba fechada", "Ctrl+Shift+T", reopen),
                None,
                item("open-pdf", "Abrir PDF…", "Ctrl+O", true),
                item("ink", "Escrever na página", "Ctrl+Shift+E", page),
                None,
                item("bookmark", "Adicionar aos favoritos…", "Ctrl+D", web),
                item("reading", "Adicionar à Lista de Leitura", "Ctrl+Shift+D", web),
                None,
                item("save-page", if pdf { "Baixar com as anotações" } else { "Salvar página no PC…" }, "Ctrl+S", page),
                item("install-app", "Instalar este site como app", "", web && !pdf),
                item("print", "Imprimir…", "Ctrl+P", page),
                item("zoom", "Zoom", &zoom, page),
                None,
                item("show-history", "Histórico", "Ctrl+H", true),
                item("show-downloads", "Downloads", "Ctrl+J", true),
                item("show-extensions", "Extensões", "", true),
                item("settings", "Configurações", "Ctrl+,", true),
            ]
        };
        Ok(Menu { items, dark: dark(&app) })
    }

    /// Tema escolhido; None = o do Windows.
    fn dark(app: &AppHandle) -> Option<bool> {
        match lock!(app, Conf).theme.as_str() {
            "dark" => Some(true),
            "light" => Some(false),
            _ => None,
        }
    }

    #[tauri::command]
    pub async fn menu_show(webview: Webview, app: AppHandle, height: f64) -> R<()> {
        guard_menu(&webview)?;
        let (win, main) = (app.get_window("menu").ok_or("sem menu")?, app.get_window("main").ok_or("sem janela")?);
        let (_, x, y) = lock!(app, Shared).menu.clone();
        let k = main.scale_factor().map_err(text_err)?;
        let at = main.inner_position().map_err(text_err)?.to_logical::<f64>(k);
        win.set_size(LogicalSize::new(MENU, height.clamp(40.0, 900.0))).map_err(text_err)?;
        win.set_position(LogicalPosition::new((at.x + x - MENU + 16.0).max(at.x - 8.0), at.y + y - 16.0)).map_err(text_err)?;
        win.show().map_err(text_err)?;
        win.set_focus().map_err(text_err)?;
        webview.set_focus().map_err(text_err)
    }

    #[tauri::command]
    pub async fn menu_hide(webview: Webview, app: AppHandle) -> R<()> {
        guard_menu(&webview)?;
        hide_menu(&app);
        lock!(app, Shared).menu_closed = None;
        if let Some(w) = app.get_window("main") {
            let _ = w.set_focus();
        }
        Ok(())
    }

    // ---------- Favoritos, leitura e histórico ----------

    #[derive(Serialize)]
    pub struct LibraryView {
        bookmarks: Vec<library::Bookmark>,
        folders: Vec<String>,
        reading: Vec<library::Visit>,
        top: Vec<library::Visit>,
        icons: std::collections::HashMap<String, String>,
        imported_from: Option<String>,
        brave: bool,
        photo: Option<String>,
    }

    fn icons_for<'a>(l: &Library, urls: impl Iterator<Item = &'a String>) -> std::collections::HashMap<String, String> {
        urls.filter_map(|u| Some((library::host(u), l.icon(u)?.clone()))).collect()
    }

    #[tauri::command]
    pub async fn library_get(webview: Webview, app: AppHandle) -> R<LibraryView> {
        guard(&webview)?;
        let photo = (lock!(app, Conf).background == "photo")
            .then(|| std::fs::read_to_string(library::data_dir(&app).join("background.txt")).ok())
            .flatten();
        let l = lock!(app, Lib);
        let top = library::top_sites(&l, 8);
        let urls = l.bookmarks.iter().map(|b| &b.url).chain(l.reading.iter().chain(&top).map(|v| &v.url));
        Ok(LibraryView {
            icons: icons_for(&l, urls),
            bookmarks: l.bookmarks.clone(),
            folders: l.folders.clone(),
            reading: l.reading.clone(),
            imported_from: l.imported_from.clone(),
            brave: library::brave_available(),
            top,
            photo,
        })
    }

    #[derive(Serialize)]
    pub struct HistoryView {
        items: Vec<library::Visit>,
        icons: std::collections::HashMap<String, String>,
    }

    #[tauri::command]
    pub async fn history_get(webview: Webview, app: AppHandle, query: String) -> R<HistoryView> {
        guard(&webview)?;
        let q = query.trim().to_lowercase();
        let l = lock!(app, Lib);
        let mut items: Vec<_> =
            l.history.iter().filter(|v| q.is_empty() || v.url.to_lowercase().contains(&q) || v.title.to_lowercase().contains(&q)).cloned().collect();
        items.sort_by_key(|v| -v.last);
        items.truncate(300);
        Ok(HistoryView { icons: icons_for(&l, items.iter().map(|v| &v.url)), items })
    }

    /// Altera a biblioteca, salva e avisa a interface.
    fn edit<T>(webview: &Webview, app: &AppHandle, f: impl FnOnce(&mut Library) -> R<T>) -> R<T> {
        guard(webview)?;
        let r = f(&mut lock!(app, Lib))?;
        library_changed(app)?;
        Ok(r)
    }

    #[tauri::command]
    pub async fn history_delete(webview: Webview, app: AppHandle, url: String) -> R<()> {
        edit(&webview, &app, |l| Ok(l.history.retain(|v| v.url != url)))
    }

    #[tauri::command]
    pub async fn history_clear(webview: Webview, app: AppHandle) -> R<()> {
        edit(&webview, &app, |l| {
            l.history.clear();
            // Os ícones também contam por onde a pessoa passou: ficam só os dos favoritos e da leitura.
            let keep: std::collections::HashSet<String> =
                l.bookmarks.iter().map(|b| library::host(&b.url)).chain(l.reading.iter().map(|r| library::host(&r.url))).collect();
            l.icons.retain(|h, _| keep.contains(h));
            Ok(())
        })?;
        lock!(app, Shared).closed.clear();
        Ok(())
    }

    #[tauri::command]
    pub async fn bookmark_save(webview: Webview, app: AppHandle, id: Option<u64>, title: String, url: String, folder: String) -> R<u64> {
        edit(&webview, &app, |l| l.save_bookmark(id, &title, &url, &folder))
    }

    #[tauri::command]
    pub async fn bookmark_delete(webview: Webview, app: AppHandle, id: u64) -> R<()> {
        edit(&webview, &app, |l| Ok(l.bookmarks.retain(|b| b.id != id)))
    }

    #[tauri::command]
    pub async fn bookmark_move(webview: Webview, app: AppHandle, id: u64, folder: String, before: Option<u64>) -> R<()> {
        edit(&webview, &app, |l| Ok(l.move_bookmark(id, &folder, before)))
    }

    #[tauri::command]
    pub async fn folder_add(webview: Webview, app: AppHandle, name: String) -> R<()> {
        edit(&webview, &app, |l| Ok(l.add_folder(&name)))
    }

    #[tauri::command]
    pub async fn folder_rename(webview: Webview, app: AppHandle, from: String, to: String) -> R<()> {
        edit(&webview, &app, |l| Ok(l.rename_folder(&from, &to)))
    }

    #[tauri::command]
    pub async fn folder_delete(webview: Webview, app: AppHandle, name: String) -> R<()> {
        edit(&webview, &app, |l| Ok(l.delete_folder(&name)))
    }

    #[tauri::command]
    pub async fn reading_delete(webview: Webview, app: AppHandle, url: String) -> R<()> {
        edit(&webview, &app, |l| Ok(l.reading.retain(|v| v.url != url)))
    }

    // ---------- Downloads ----------

    #[tauri::command]
    pub async fn downloads_get(webview: Webview, app: AppHandle) -> R<Vec<Download>> {
        guard(&webview)?;
        Ok(lock!(app, Shared).downloads.clone())
    }

    #[tauri::command]
    pub async fn download_open(webview: Webview, app: AppHandle, id: u32, folder: bool) -> R<()> {
        guard(&webview).or_else(|_| guard_card(&webview))?;
        let d = lock!(app, Shared).downloads.iter().find(|d| d.id == id && d.state == "done").cloned();
        let p = d.ok_or("o arquivo ainda não está pronto")?.path;
        if !p.exists() {
            return Err("O arquivo foi movido ou apagado.".into());
        }
        if !folder && study::is_pdf_path(&p) {
            ensure_main(&app, true)?;
            return open_file(&app, Url::from_file_path(p).map_err(|_| "caminho inválido")?);
        }
        if folder { tauri_plugin_opener::reveal_item_in_dir(p) } else { tauri_plugin_opener::open_path(p, None::<&str>) }.map_err(text_err)
    }

    #[tauri::command]
    pub async fn download_cancel(webview: Webview, app: AppHandle, id: u32) -> R<()> {
        guard(&webview).or_else(|_| guard_card(&webview))?;
        let (win, tab) = {
            let mut s = lock!(app, Shared);
            let d = s.downloads.iter_mut().find(|d| d.id == id && d.state == "active").ok_or("o download já terminou")?;
            d.state = "canceled".into();
            (d.win.clone(), d.tab.filter(|_| d.deaf))
        };
        engine::cancel_download(&app, id);
        if let Some(t) = tab {
            after_download(&app, t, true);
        }
        downloads_changed(&app, &win);
        Ok(())
    }

    // ---------- Aviso de download ----------

    /// Largura da janelinha, com 16 de folga de cada lado para a sombra.
    const CARD: f64 = 372.0;

    fn guard_card(wv: &Webview) -> R<()> {
        wv.label().starts_with("aviso-").then_some(()).ok_or("negado".into())
    }

    /// Abre (ou atualiza) o aviso por cima da janela em que o download começou.
    pub fn card(app: &AppHandle, win: &str) -> R<()> {
        static ONE: Mutex<()> = Mutex::new(());
        let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
        let label = format!("aviso-{win}");
        if let Some(c) = app.get_webview(&label) {
            return c.eval("window.go?.()").map_err(text_err);
        }
        let Some(owner) = app.get_window(win) else { return Ok(()) };
        let w = WindowBuilder::new(app, &label)
            .owner(&owner)
            .map_err(text_err)?
            .title("Aviso do Orla")
            .inner_size(CARD, 120.0)
            .decorations(false)
            .transparent(true)
            .shadow(false)
            .resizable(false)
            .skip_taskbar(true)
            .focused(false)
            .visible(false)
            .build()
            .map_err(text_err)?;
        let b = WebviewBuilder::new(&label, WebviewUrl::App("aviso.html".into()))
            .data_directory(library::data_dir(app).join("ui"))
            .transparent(true)
            .focused(false)
            .auto_resize()
            .disable_drag_drop_handler();
        w.add_child(b, LogicalPosition::new(0.0, 0.0), LogicalSize::new(CARD, 120.0)).map(drop).map_err(text_err)
    }

    /// Canto de cima, à direita, logo abaixo da barra. Acompanha a janela quando ela se move.
    pub fn card_place(app: &AppHandle, win: &str, height: Option<f64>) {
        let (Some(w), Some(owner)) = (app.get_window(&format!("aviso-{win}")), app.get_window(win)) else { return };
        if height.is_none() && !w.is_visible().unwrap_or(false) {
            return;
        }
        let k = owner.scale_factor().unwrap_or(1.0);
        let (Ok(at), Ok(size)) = (owner.inner_position(), owner.inner_size()) else { return };
        let (at, size) = (at.to_logical::<f64>(k), size.to_logical::<f64>(k));
        let top = if win == "main" { TOOLBAR + if lock!(app, Shared).tabs.len() > 1 { TABS } else { 0.0 } } else { 6.0 };
        if let Some(h) = height {
            let _ = w.set_size(LogicalSize::new(CARD, h.clamp(40.0, 500.0)));
        }
        let _ = w.set_position(LogicalPosition::new(at.x + size.width - CARD + 2.0, at.y + top - 8.0));
    }

    #[derive(Serialize)]
    pub struct Card {
        items: Vec<Download>,
        dark: Option<bool>,
    }

    #[tauri::command]
    pub async fn card_get(webview: Webview, app: AppHandle) -> R<Card> {
        guard_card(&webview)?;
        let win = webview.label().trim_start_matches("aviso-").to_string();
        let items = lock!(app, Shared).downloads.iter().filter(|d| d.win == win).take(20).cloned().collect();
        Ok(Card { items, dark: dark(&app) })
    }

    /// Devolve se o aviso ficou na tela.
    #[tauri::command]
    pub async fn card_show(webview: Webview, app: AppHandle, height: f64) -> R<bool> {
        guard_card(&webview)?;
        let win = webview.label().trim_start_matches("aviso-").to_string();
        let owner = app.get_window(&win).ok_or("sem janela")?;
        if owner.is_fullscreen().unwrap_or(false) || owner.is_minimized().unwrap_or(false) {
            return Ok(false);
        }
        card_place(&app, &win, Some(height));
        let w = webview.window();
        if !w.is_visible().unwrap_or(false) {
            engine::show_quietly(&w);
        }
        Ok(true)
    }

    #[tauri::command]
    pub async fn card_hide(webview: Webview) -> R<()> {
        guard_card(&webview)?;
        webview.window().hide().map_err(text_err)
    }

    /// Limpa a lista; os arquivos continuam no PC.
    #[tauri::command]
    pub async fn downloads_clear(webview: Webview, app: AppHandle) -> R<()> {
        guard(&webview)?;
        lock!(app, Shared).downloads.retain(|d| d.state == "active");
        save_downloads(&app);
        let _ = app.emit_to("ui", "downloads", ());
        Ok(())
    }

    // ---------- Configurações ----------

    #[tauri::command]
    pub async fn settings_set(webview: Webview, app: AppHandle, value: Settings) -> R<()> {
        guard(&webview)?;
        save_conf(&app, |c| *c = value)?;
        app.webviews().values().filter(|w| w.label() != "ui").for_each(blocker::apply_strict);
        Ok(())
    }

    #[tauri::command]
    pub async fn default_get(webview: Webview) -> R<bool> {
        guard(&webview)?;
        Ok(engine::is_default())
    }

    /// O Windows só deixa a própria pessoa trocar o navegador padrão: abre a tela dele já no Orla.
    #[tauri::command]
    pub async fn default_set(webview: Webview) -> R<()> {
        guard(&webview)?;
        tauri_plugin_opener::open_url("ms-settings:defaultapps?registeredAppUser=Orla", None::<&str>).map_err(text_err)
    }

    #[tauri::command]
    pub async fn import_brave(webview: Webview, app: AppHandle) -> R<()> {
        edit(&webview, &app, library::import_brave)
    }

    #[tauri::command]
    pub async fn clear_sites(webview: Webview, app: AppHandle) -> R<()> {
        guard(&webview)?;
        blocker::clear_site_data(&app.get_webview("keeper").ok_or("tente de novo")?);
        save_conf(&app, |c| c.photo.clear()).map(drop)
    }

    #[tauri::command]
    pub async fn pick_photo(webview: Webview, app: AppHandle) -> R<bool> {
        use base64::Engine as _;
        guard(&webview)?;
        let Some(f) = app.dialog().file().add_filter("Imagens", &["jpg", "jpeg", "png", "webp"]).blocking_pick_file() else {
            return Ok(false);
        };
        let p = f.into_path().map_err(text_err)?;
        let b = std::fs::read(&p).map_err(text_err)?;
        if b.len() > 20 * 1024 * 1024 {
            return Err("Escolha uma imagem de até 20 MB.".into());
        }
        let kind = match &b[..b.len().min(12)] {
            [0x89, b'P', b'N', b'G', ..] => "png",
            [0xff, 0xd8, ..] => "jpeg",
            [b'R', b'I', b'F', b'F', _, _, _, _, b'W', b'E', b'B', b'P'] => "webp",
            _ => return Err("Esse arquivo não é uma imagem.".into()),
        };
        let data = format!("data:image/{kind};base64,{}", base64::engine::general_purpose::STANDARD.encode(b));
        std::fs::write(library::data_dir(&app).join("background.txt"), data).map_err(text_err)?;
        save_conf(&app, |c| c.background = "photo".into())?;
        library_changed(&app)?;
        Ok(true)
    }

    // ---------- Senhas ----------

    fn logins_changed(app: &AppHandle) {
        for t in lock!(app, Shared).tabs.iter_mut() {
            t.logins = if t.pdf { 0 } else { passwords::for_page(&t.url).len() };
        }
        emit(app);
    }

    #[tauri::command]
    pub async fn pass_list(webview: Webview) -> R<Vec<passwords::Entry>> {
        guard(&webview)?;
        Ok(passwords::list())
    }

    #[tauri::command]
    pub async fn pass_import(webview: Webview, app: AppHandle) -> R<Option<passwords::Imported>> {
        guard(&webview)?;
        let mut d = app.dialog().file().set_title("Escolha o arquivo de senhas").add_filter("Senhas (CSV)", &["csv"]);
        if let Ok(desk) = app.path().desktop_dir() {
            d = d.set_directory(desk);
        }
        // Só em testes: sem janela de escolha.
        let test = std::env::var_os("ORLA_TEST_CSV").filter(|_| cfg!(debug_assertions));
        let file = match test {
            Some(f) => f.into(),
            None => match d.blocking_pick_file() {
                Some(f) => f.into_path().map_err(text_err)?,
                None => return Ok(None),
            },
        };
        let r = passwords::import(&app, file)?;
        logins_changed(&app);
        Ok(Some(r))
    }

    #[tauri::command]
    pub async fn pass_delete(webview: Webview, app: AppHandle, id: Option<u32>) -> R<()> {
        guard(&webview)?;
        passwords::delete(&app, id)?;
        logins_changed(&app);
        Ok(())
    }

    #[tauri::command]
    pub async fn pass_copy(webview: Webview, app: AppHandle, id: u32) -> R<()> {
        guard(&webview)?;
        passwords::copy(&app, id)
    }

    /// Apaga o arquivo CSV que acabou de ser importado.
    #[tauri::command]
    pub async fn pass_forget_file(webview: Webview) -> R<()> {
        guard(&webview)?;
        passwords::delete_source()
    }

    // ---------- Extensões ----------

    fn installed(app: &AppHandle) -> Vec<Installed> {
        library::read(app, "extensions.json").unwrap_or_default()
    }

    fn keeper(app: &AppHandle) -> R<Webview> {
        app.get_webview("keeper").ok_or("tente de novo".into())
    }

    #[tauri::command]
    pub async fn ext_list(webview: Webview, app: AppHandle) -> R<Vec<Installed>> {
        guard(&webview)?;
        let real = engine::ext_list(&keeper(&app)?)?;
        // Vale o que o motor diz: mostra só o que está mesmo instalado.
        Ok(installed(&app)
            .into_iter()
            .filter_map(|mut e| {
                e.enabled = real.iter().find(|r| r.id == e.id)?.enabled;
                Some(e)
            })
            .collect())
    }

    /// Baixa da loja e mostra o que a extensão pede. Ainda não instala.
    #[tauri::command]
    pub async fn ext_store(webview: Webview, app: AppHandle, link: String) -> R<Pending> {
        guard(&webview)?;
        let id = extensions::store_id(&link).ok_or("Cole o link de uma extensão da Chrome Web Store.")?;
        let dir = library::data_dir(&app).join("extensions").join(&id);
        if installed(&app).iter().any(|e| e.dir == dir) {
            return Err("Essa extensão já está instalada.".into());
        }
        extensions::unpack(&extensions::download(&id)?, &dir)?;
        let p = extensions::inspect(&dir, true)?;
        lock!(app, Shared).pending = Some(p.clone());
        Ok(p)
    }

    #[tauri::command]
    pub async fn ext_folder(webview: Webview, app: AppHandle, path: Option<PathBuf>) -> R<Option<Pending>> {
        guard(&webview)?;
        let dir = match path {
            Some(p) => p,
            None => match app.dialog().file().blocking_pick_folder() {
                Some(d) => d.into_path().map_err(text_err)?,
                None => return Ok(None),
            },
        };
        let p = extensions::inspect(&dir, false)?;
        lock!(app, Shared).pending = Some(p.clone());
        Ok(Some(p))
    }

    #[tauri::command]
    pub async fn ext_install(webview: Webview, app: AppHandle) -> R<()> {
        guard(&webview)?;
        let p = lock!(app, Shared).pending.take().ok_or("nada para instalar")?;
        let (id, name) = engine::ext_add(&keeper(&app)?, &p.dir)?;
        let mut all = installed(&app);
        all.retain(|e| e.id != id);
        let name = if name.is_empty() { p.name } else { name };
        all.push(Installed { id, name, version: p.version, dir: p.dir, owned: p.owned, page: p.page, enabled: true });
        library::write(&app, "extensions.json", &all)
    }

    #[tauri::command]
    pub async fn ext_cancel(webview: Webview, app: AppHandle) -> R<()> {
        guard(&webview)?;
        if let Some(p) = lock!(app, Shared).pending.take().filter(|p| p.owned) {
            let _ = std::fs::remove_dir_all(p.dir);
        }
        Ok(())
    }

    #[tauri::command]
    pub async fn ext_toggle(webview: Webview, app: AppHandle, id: String, on: bool) -> R<()> {
        guard(&webview)?;
        engine::ext_change(&keeper(&app)?, id, Some(on))
    }

    #[tauri::command]
    pub async fn ext_remove(webview: Webview, app: AppHandle, id: String) -> R<()> {
        guard(&webview)?;
        engine::ext_change(&keeper(&app)?, id.clone(), None)?;
        let mut all = installed(&app);
        // Só apaga pastas que o próprio Orla criou.
        for e in all.iter().filter(|e| e.id == id && e.owned) {
            let _ = std::fs::remove_dir_all(&e.dir);
        }
        all.retain(|e| e.id != id);
        library::write(&app, "extensions.json", &all)
    }

    #[tauri::command]
    pub async fn ext_open(webview: Webview, app: AppHandle, id: String) -> R<()> {
        guard(&webview)?;
        let e = installed(&app).into_iter().find(|e| e.id == id).ok_or("extensão não encontrada")?;
        let page = e.page.ok_or("Essa extensão funciona sozinha, sem tela própria.")?;
        let u = Url::parse(&format!("chrome-extension://{id}/{page}")).map_err(text_err)?;
        open_tab(&app, Some(u), false, true).map(drop)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn entende_o_que_foi_digitado() {
        const D: &str = "https://www.google.com/search?q=";
        let r = |s: &str| resolve_input(s, D).map(String::from);
        assert_eq!(r("example.com").unwrap(), "https://example.com/");
        assert_eq!(r("http://a.org/x").unwrap(), "http://a.org/x");
        assert_eq!(r("localhost:3000").unwrap(), "http://localhost:3000/");
        assert_eq!(r("192.168.0.1").unwrap(), "http://192.168.0.1/");
        for busca in ["como fazer pão", "3.14", "oi...", "javascript:alert(1)", "node.js tutorial"] {
            assert!(r(busca).unwrap().starts_with(D), "{busca}");
        }
        assert!(r("   ").is_none());
    }

    #[test]
    fn atalhos() {
        assert_eq!(shortcut(0x54, true, false, false), Some("new-tab"));
        assert_eq!(shortcut(0x54, true, true, false), Some("reopen"));
        assert_eq!(shortcut(0x09, true, true, false), Some("prev-tab"));
        assert_eq!(shortcut(0x33, true, false, false), Some("tab-3"));
        assert_eq!(shortcut(0x25, false, false, true), Some("back"));
        assert_eq!(shortcut(0x51, true, false, true), None); // AltGr
        assert_eq!(shortcut(0x54, false, false, false), None);
        assert_eq!(shortcut(0x43, true, false, false), None); // copiar continua com a página
    }

    #[test]
    fn modos_de_abrir() {
        let a = |s: &str| launch(&["orla.exe".into(), s.into()]);
        assert!(matches!(a("--app=https://x.com/"), Launch::App(_)));
        assert!(matches!(a("https://x.com/"), Launch::Open(_)));
        assert!(matches!(a("--app=file:///c:/x"), Launch::Normal));
        assert!(matches!(a("C:\\Meus PDFs\\prova.PDF"), Launch::Open(_)));
        assert!(matches!(a("C:\\x\\salva.html"), Launch::Open(_)));
        assert!(matches!(a("C:\\x\\y.exe"), Launch::Normal));
    }

    #[test]
    fn nome_livre_para_download() {
        let d = std::env::temp_dir();
        let used = d.join("orla-x.txt");
        assert_eq!(free_path(&d, "orla-x.txt", |p| p == used), d.join("orla-x (2).txt"));
    }
}
