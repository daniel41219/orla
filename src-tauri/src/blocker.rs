// Bloqueador de rastreadores e anúncios.
//
// Usa o adblock-rust (o mesmo motor do Brave) com a lista própria do Orla
// (lists/orla-base.txt) e, se existirem, as listas extras em lists/*.txt
// (rode scripts/update-lists.ps1 para baixar EasyList e EasyPrivacy).
//
// No Windows, cada pedido de rede de uma aba passa por aqui antes de sair.
// Também liga a prevenção de rastreamento "Estrita" do WebView2 e envia o
// sinal Global Privacy Control (Sec-GPC: 1) em todos os pedidos.

use std::sync::atomic::{AtomicBool, Ordering};
use tauri::{AppHandle, Webview};

/// Interruptores ligados às Configurações.
pub static BLOCK: AtomicBool = AtomicBool::new(true);
pub static GPC: AtomicBool = AtomicBool::new(true);
pub static STRICT: AtomicBool = AtomicBool::new(true);

#[cfg(windows)]
mod imp {
    use super::{BLOCK, GPC, STRICT};
    use std::sync::atomic::Ordering;
    use adblock::request::Request;
    use adblock::Engine;
    use std::cell::RefCell;
    use tauri::{AppHandle, Manager, Webview};
    use webview2_com::Microsoft::Web::WebView2::Win32::*;
    use webview2_com::{take_pwstr, WebResourceRequestedEventHandler};
    use windows::core::{w, Interface, PWSTR};
    use windows::Win32::System::Com::IStream;

    // Todos os eventos do WebView2 chegam na thread principal, então o motor vive lá.
    thread_local! {
        static ENGINE: RefCell<Option<Engine>> = const { RefCell::new(None) };
    }

    pub fn init(app: &AppHandle) {
        let mut rules = String::from(include_str!("../lists/orla-base.txt"));
        if let Ok(dir) = app.path().resource_dir() {
            if let Ok(entries) = std::fs::read_dir(dir.join("lists")) {
                for e in entries.flatten() {
                    let p = e.path();
                    let extra = p.extension().is_some_and(|x| x == "txt")
                        && p.file_name().is_some_and(|n| n != "orla-base.txt");
                    if extra {
                        if let Ok(text) = std::fs::read_to_string(&p) {
                            rules.push('\n');
                            rules.push_str(&text);
                        }
                    }
                }
            }
        }
        let engine = Engine::new_with_list_text(rules);
        ENGINE.with(|e| *e.borrow_mut() = Some(engine));
    }

    fn kind(ctx: COREWEBVIEW2_WEB_RESOURCE_CONTEXT) -> &'static str {
        match ctx {
            COREWEBVIEW2_WEB_RESOURCE_CONTEXT_SCRIPT => "script",
            COREWEBVIEW2_WEB_RESOURCE_CONTEXT_IMAGE => "image",
            COREWEBVIEW2_WEB_RESOURCE_CONTEXT_STYLESHEET => "stylesheet",
            COREWEBVIEW2_WEB_RESOURCE_CONTEXT_FONT => "font",
            COREWEBVIEW2_WEB_RESOURCE_CONTEXT_MEDIA => "media",
            COREWEBVIEW2_WEB_RESOURCE_CONTEXT_XML_HTTP_REQUEST
            | COREWEBVIEW2_WEB_RESOURCE_CONTEXT_FETCH => "xmlhttprequest",
            COREWEBVIEW2_WEB_RESOURCE_CONTEXT_WEBSOCKET => "websocket",
            COREWEBVIEW2_WEB_RESOURCE_CONTEXT_PING => "ping",
            _ => "other",
        }
    }

    fn should_block(url: &str, source: &str, ctx: COREWEBVIEW2_WEB_RESOURCE_CONTEXT) -> bool {
        if !url.starts_with("http") {
            return false;
        }
        let Ok(req) = Request::new(url, source, kind(ctx), "GET") else {
            return false;
        };
        ENGINE.with(|e| {
            e.borrow()
                .as_ref()
                .is_some_and(|eng| eng.check_network_request(&req).should_block())
        })
    }

    pub fn attach(wv: &Webview, app: AppHandle, id: u32) {
        let _ = wv.with_webview(move |pw| unsafe {
            if let Err(e) = attach_inner(pw.controller(), pw.environment(), app, id) {
                eprintln!("Orla: bloqueador não iniciou na aba {id}: {e:?}");
            }
        });
    }

    /// Prevenção de rastreamento nativa do WebView2: "Estrita" ou "Equilibrada".
    unsafe fn set_strict(core: &ICoreWebView2, strict: bool) {
        if let Ok(c13) = core.cast::<ICoreWebView2_13>() {
            if let Ok(p3) = c13.Profile().and_then(|p| p.cast::<ICoreWebView2Profile3>()) {
                let _ = p3.SetPreferredTrackingPreventionLevel(if strict {
                    COREWEBVIEW2_TRACKING_PREVENTION_LEVEL_STRICT
                } else {
                    COREWEBVIEW2_TRACKING_PREVENTION_LEVEL_BALANCED
                });
            }
        }
    }

    pub fn apply_strict(wv: &Webview) {
        let strict = STRICT.load(Ordering::Relaxed);
        let _ = wv.with_webview(move |pw| unsafe {
            if let Ok(core) = pw.controller().CoreWebView2() {
                set_strict(&core, strict);
            }
        });
    }

    /// Apaga cookies, cache e dados de sites de todas as abas (o perfil é compartilhado).
    pub fn clear_site_data(wv: &Webview) {
        let _ = wv.with_webview(|pw| unsafe {
            let profile = pw
                .controller()
                .CoreWebView2()
                .and_then(|c| c.cast::<ICoreWebView2_13>())
                .and_then(|c| c.Profile())
                .and_then(|p| p.cast::<ICoreWebView2Profile2>());
            if let Ok(p) = profile {
                let done = webview2_com::ClearBrowsingDataCompletedHandler::create(Box::new(|_| Ok(())));
                let _ = p.ClearBrowsingDataAll(&done);
            }
        });
    }

    unsafe fn attach_inner(
        controller: ICoreWebView2Controller,
        env: ICoreWebView2Environment,
        app: AppHandle,
        id: u32,
    ) -> windows::core::Result<()> {
        let core = controller.CoreWebView2()?;

        set_strict(&core, STRICT.load(Ordering::Relaxed));

        // Escuta todos os pedidos, inclusive os de iframes e workers quando o WebView2 permite.
        match core.cast::<ICoreWebView2_22>() {
            Ok(c22) => c22.AddWebResourceRequestedFilterWithRequestSourceKinds(
                w!("*"),
                COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL,
                COREWEBVIEW2_WEB_RESOURCE_REQUEST_SOURCE_KINDS_ALL,
            )?,
            Err(_) => core.AddWebResourceRequestedFilter(w!("*"), COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL)?,
        }

        let handler = WebResourceRequestedEventHandler::create(Box::new(move |sender, args| {
            let (Some(sender), Some(args)) = (sender, args) else {
                return Ok(());
            };
            let req = args.Request()?;

            if GPC.load(Ordering::Relaxed) {
                if let Ok(h) = req.Headers() {
                    let _ = h.SetHeader(w!("Sec-GPC"), w!("1"));
                }
            }
            if !BLOCK.load(Ordering::Relaxed) {
                return Ok(());
            }

            let mut ctx = COREWEBVIEW2_WEB_RESOURCE_CONTEXT::default();
            args.ResourceContext(&mut ctx)?;
            // Navegações de página inteira nunca são bloqueadas aqui.
            if ctx == COREWEBVIEW2_WEB_RESOURCE_CONTEXT_DOCUMENT {
                return Ok(());
            }

            let mut uri = PWSTR::null();
            req.Uri(&mut uri)?;
            let url = take_pwstr(uri);
            let mut src = PWSTR::null();
            sender.Source(&mut src)?;
            let source = take_pwstr(src);

            if should_block(&url, &source, ctx) {
                let resp = env.CreateWebResourceResponse(
                    None::<&IStream>,
                    403,
                    w!("Bloqueado pelo Orla"),
                    w!(""),
                )?;
                args.SetResponse(&resp)?;
                crate::add_blocked(&app, id);
            }
            Ok(())
        }));

        let mut token = 0i64;
        core.add_WebResourceRequested(&handler, &mut token)?;
        Ok(())
    }
}

#[cfg(not(windows))]
mod imp {
    use tauri::{AppHandle, Webview};
    // TODO: macOS (WKContentRuleList) e Linux (WebKitGTK UserContentFilter).
    pub fn init(_app: &AppHandle) {}
    pub fn attach(_wv: &Webview, _app: AppHandle, _id: u32) {}
    pub fn apply_strict(_wv: &Webview) {}
    pub fn clear_site_data(_wv: &Webview) {}
}

pub fn configure(block: bool, gpc: bool, strict: bool) {
    BLOCK.store(block, Ordering::Relaxed);
    GPC.store(gpc, Ordering::Relaxed);
    STRICT.store(strict, Ordering::Relaxed);
}

pub fn apply_strict(wv: &Webview) {
    imp::apply_strict(wv)
}

pub fn clear_site_data(wv: &Webview) {
    imp::clear_site_data(wv)
}

pub fn init(app: &AppHandle) {
    imp::init(app)
}

pub fn attach(wv: &Webview, app: AppHandle, id: u32) {
    imp::attach(wv, app, id)
}
