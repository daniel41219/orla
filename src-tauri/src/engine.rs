// Ligação com o WebView2: atalhos de teclado, endereço, voltar/avançar, ícone do
// site, tela cheia, salvar página e extensões.

#[cfg(windows)]
mod imp {
    use base64::Engine as _;
    use std::result::Result; // o glob do webview2_com traz outro
    use std::sync::mpsc::{channel, Sender};
    use std::time::Duration;
    use tauri::{AppHandle, Webview};
    use webview2_com::Microsoft::Web::WebView2::Win32::*;
    use webview2_com::*;
    use windows::core::{Interface, BOOL, HSTRING, PWSTR};
    use windows::Win32::System::Com::IStream;
    use windows::Win32::UI::Input::KeyboardAndMouse::{GetKeyState, VK_CONTROL, VK_MENU, VK_SHIFT};

    fn text(f: impl FnOnce(*mut PWSTR) -> windows::core::Result<()>) -> String {
        let mut p = PWSTR::null();
        match f(&mut p) {
            Ok(()) => take_pwstr(p),
            Err(_) => String::new(),
        }
    }

    /// Atalhos do navegador. Vêm do motor, então a página não consegue forjar nem bloquear.
    pub fn attach_keys(wv: &Webview, app: AppHandle) {
        let _ = wv.with_webview(move |pw| unsafe {
            let mut token = 0i64;
            let handler = AcceleratorKeyPressedEventHandler::create(Box::new(move |_, args| {
                let Some(args) = args else { return Ok(()) };
                let mut kind = COREWEBVIEW2_KEY_EVENT_KIND::default();
                args.KeyEventKind(&mut kind)?;
                if kind != COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN && kind != COREWEBVIEW2_KEY_EVENT_KIND_SYSTEM_KEY_DOWN {
                    return Ok(());
                }
                let mut vk = 0u32;
                args.VirtualKey(&mut vk)?;
                let down = |k: i32| GetKeyState(k) < 0;
                let (c, s, a) = (down(VK_CONTROL.0 as i32), down(VK_SHIFT.0 as i32), down(VK_MENU.0 as i32));
                if let Some(action) = crate::shortcut(vk, c, s, a) {
                    args.SetHandled(true)?;
                    crate::dispatch(&app, action);
                }
                Ok(())
            }));
            let _ = pw.controller().add_AcceleratorKeyPressed(&handler, &mut token);
        });
    }

    /// Janelas de "site como app" só têm o atalho da caneta.
    pub fn attach_ink_key(wv: &Webview, app: AppHandle) {
        let me = wv.clone();
        let _ = wv.with_webview(move |pw| unsafe {
            let mut token = 0i64;
            let handler = AcceleratorKeyPressedEventHandler::create(Box::new(move |_, args| {
                let Some(args) = args else { return Ok(()) };
                let mut kind = COREWEBVIEW2_KEY_EVENT_KIND::default();
                args.KeyEventKind(&mut kind)?;
                let mut vk = 0u32;
                args.VirtualKey(&mut vk)?;
                let down = |k: i32| GetKeyState(k) < 0;
                let keys = (down(VK_CONTROL.0 as i32), down(VK_SHIFT.0 as i32), down(VK_MENU.0 as i32));
                if kind == COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN && crate::shortcut(vk, keys.0, keys.1, keys.2) == Some("ink") {
                    args.SetHandled(true)?;
                    let (app, me) = (app.clone(), me.clone());
                    std::thread::spawn(move || crate::study::toggle(&app, &me));
                }
                Ok(())
            }));
            let _ = pw.controller().add_AcceleratorKeyPressed(&handler, &mut token);
        });
    }

    /// Avisa quando uma página inteira (não um quadro dentro dela) responde com um PDF.
    pub fn attach_pdf(wv: &Webview, app: AppHandle) {
        let label = wv.label().to_string();
        let _ = wv.with_webview(move |pw| unsafe {
            if let Err(e) = pdf_events(&pw.controller(), app, label) {
                eprintln!("Orla: leitor de PDF: {e:?}");
            }
        });
    }

    unsafe fn pdf_events(controller: &ICoreWebView2Controller, app: AppHandle, label: String) -> windows::core::Result<()> {
        let core = controller.CoreWebView2()?.cast::<ICoreWebView2_2>()?;
        let mut token = 0i64;
        let going = std::rc::Rc::new(std::cell::RefCell::new(String::new()));
        let g = going.clone();
        core.add_NavigationStarting(
            &NavigationStartingEventHandler::create(Box::new(move |_, args| {
                if let Some(a) = args {
                    *g.borrow_mut() = text(|p| a.Uri(p));
                }
                Ok(())
            })),
            &mut token,
        )?;
        core.add_WebResourceResponseReceived(
            &WebResourceResponseReceivedEventHandler::create(Box::new(move |_, args| {
                let Some(args) = args else { return Ok(()) };
                let req = args.Request()?;
                let url = text(|p| req.Uri(p));
                let bare = |u: &str| u.split('#').next().unwrap_or("").to_string();
                if !url.starts_with("http") || bare(&url) != bare(&going.borrow()) || text(|p| req.Method(p)) != "GET" {
                    return Ok(());
                }
                let res = args.Response()?;
                let mut code = 0i32;
                res.StatusCode(&mut code)?;
                let heads = res.Headers()?;
                let head = |n: &str| text(|p| heads.GetHeader(&HSTRING::from(n), p));
                if code != 200 || !head("Content-Type").to_ascii_lowercase().starts_with("application/pdf") {
                    return Ok(());
                }
                let disposition = head("Content-Disposition");
                if disposition.trim_start().to_ascii_lowercase().starts_with("attachment") {
                    return Ok(()); // o site pediu download
                }
                going.borrow_mut().clear(); // uma vez por navegação
                let sent = req.Headers()?;
                let headers = ["Cookie", "Authorization", "User-Agent", "Referer", "Accept-Language"]
                    .into_iter()
                    .map(|n| (n, text(|p| sent.GetHeader(&HSTRING::from(n), p))))
                    .filter(|(_, v)| !v.is_empty())
                    .collect();
                crate::study::on_pdf(&app, &label, crate::study::Fetch { url, headers, disposition });
                Ok(())
            })),
            &mut token,
        )?;
        Ok(())
    }

    pub type Env = ICoreWebView2Environment;

    /// Aba aberta por uma página: as duas precisam usar o mesmo ambiente do motor.
    pub fn with_env(b: tauri::webview::WebviewBuilder<tauri::Wry>, env: Env) -> tauri::webview::WebviewBuilder<tauri::Wry> {
        b.with_environment(env)
    }

    /// Objetos do motor só podem ser usados na thread principal; isto os leva até lá de volta.
    struct Main<T>(T);
    unsafe impl<T> Send for Main<T> {}
    impl<T> Main<T> {
        fn get(self) -> T {
            self.0
        }
    }

    /// `window.open` sem tamanho e links para outra aba. A aba nova fica ligada à página que pediu:
    /// Gmail, Drive e outros escrevem nela, esperam por ela ou avisam que foi bloqueada se não vier nada.
    /// Janelinhas com tamanho continuam com o motor (veja `on_new_window`).
    pub fn attach_popups(wv: &Webview, app: AppHandle, private: bool) {
        let _ = wv.with_webview(move |pw| unsafe {
            let (env, mut token) = (pw.environment(), 0i64);
            let handler = NewWindowRequestedEventHandler::create(Box::new(move |_, args| {
                let Some(args) = args else { return Ok(()) };
                let mut sized = BOOL(0);
                args.WindowFeatures()?.HasSize(&mut sized)?;
                if sized.as_bool() {
                    return Ok(());
                }
                let url = text(|p| args.Uri(p));
                args.SetHandled(true)?;
                let pack = Main((args.GetDeferral()?, args, env.clone()));
                let app = app.clone();
                // Fora deste aviso: criar uma aba aqui dentro travaria o motor.
                std::thread::spawn(move || {
                    let ready = crate::ensure_main(&app, false);
                    let h = app.clone();
                    let _ = app.run_on_main_thread(move || {
                        let (deferral, args, env) = pack.get();
                        let made = ready.and_then(|_| crate::open_popup(&h, &url, private, env));
                        let Ok(id) = made else {
                            let _ = deferral.Complete();
                            return;
                        };
                        let Some(tab) = crate::view(&h, id) else {
                            let _ = deferral.Complete();
                            return;
                        };
                        let pack = Main((deferral, args));
                        let _ = tab.with_webview(move |pw| {
                            let (deferral, args) = pack.get();
                            if let Ok(core) = pw.controller().CoreWebView2() {
                                let _ = args.SetNewWindow(&core);
                            }
                            let _ = deferral.Complete();
                        });
                        std::thread::spawn(move || crate::select_tab(&h, id));
                    });
                });
                Ok(())
            }));
            if let Err(e) = pw.controller().CoreWebView2().and_then(|c| c.add_NewWindowRequested(&handler, &mut token)) {
                eprintln!("Orla: janelas novas: {e:?}");
            }
        });
    }

    /// O motor oferece guardar as senhas novas que a pessoa digita, cifradas no perfil do Orla.
    pub fn offer_passwords(wv: &Webview) {
        let _ = wv.with_webview(|pw| unsafe {
            let s = pw.controller().CoreWebView2().and_then(|c| c.Settings()).and_then(|s| s.cast::<ICoreWebView2Settings4>());
            if let Err(e) = s.and_then(|s| s.SetIsPasswordAutosaveEnabled(true)) {
                eprintln!("Orla: guardar senhas: {e:?}");
            }
        });
    }

    pub fn attach_tab(wv: &Webview, app: AppHandle, id: u32) {
        let _ = wv.with_webview(move |pw| unsafe {
            if let Err(e) = tab_events(&pw.controller(), app, id) {
                eprintln!("Orla: eventos da aba {id}: {e:?}");
            }
        });
    }

    unsafe fn tab_events(controller: &ICoreWebView2Controller, app: AppHandle, id: u32) -> windows::core::Result<()> {
        let core = controller.CoreWebView2()?;
        let mut token = 0i64;

        let h = app.clone();
        core.add_SourceChanged(
            &SourceChangedEventHandler::create(Box::new(move |w, _| {
                if let Some(w) = w {
                    crate::on_source(&h, id, &text(|p| w.Source(p)));
                }
                Ok(())
            })),
            &mut token,
        )?;

        let h = app.clone();
        core.add_HistoryChanged(
            &HistoryChangedEventHandler::create(Box::new(move |w, _| {
                if let Some(w) = w {
                    let (mut b, mut f) = (BOOL(0), BOOL(0));
                    w.CanGoBack(&mut b)?;
                    w.CanGoForward(&mut f)?;
                    crate::on_history(&h, id, b.as_bool(), f.as_bool());
                }
                Ok(())
            })),
            &mut token,
        )?;

        let h = app.clone();
        core.add_ContainsFullScreenElementChanged(
            &ContainsFullScreenElementChangedEventHandler::create(Box::new(move |w, _| {
                if let Some(w) = w {
                    let mut on = BOOL(0);
                    w.ContainsFullScreenElement(&mut on)?;
                    crate::on_fullscreen(&h, on.as_bool());
                }
                Ok(())
            })),
            &mut token,
        )?;

        // A página pediu para se fechar (fim de um login, por exemplo).
        let h = app.clone();
        core.add_WindowCloseRequested(
            &WindowCloseRequestedEventHandler::create(Box::new(move |_, _| {
                let h = h.clone();
                std::thread::spawn(move || {
                    // O motor fecha a aba que virou download; o aviso do download pode chegar logo depois.
                    for _ in 0..20 {
                        if !crate::tab(&h, id).is_some_and(|t| t.waiting) || crate::downloading(&h, id) {
                            break;
                        }
                        std::thread::sleep(Duration::from_millis(100));
                    }
                    crate::close_tab(&h, id)
                });
                Ok(())
            })),
            &mut token,
        )?;

        if let Ok(c15) = core.cast::<ICoreWebView2_15>() {
            c15.add_FaviconChanged(
                &FaviconChangedEventHandler::create(Box::new(move |w, _| {
                    let Some(w) = w.and_then(|w| w.cast::<ICoreWebView2_15>().ok()) else { return Ok(()) };
                    let page = text(|p| w.Source(p));
                    let h = app.clone();
                    let done = GetFaviconCompletedHandler::create(Box::new(move |_, stream| {
                        if let Some(png) = stream.and_then(|s| read_stream(&s)) {
                            crate::on_favicon(&h, id, &page, png);
                        }
                        Ok(())
                    }));
                    w.GetFavicon(COREWEBVIEW2_FAVICON_IMAGE_FORMAT_PNG, &done)
                })),
                &mut token,
            )?;
        }
        Ok(())
    }

    unsafe fn read_stream(s: &IStream) -> Option<String> {
        let mut out = vec![];
        let mut buf = [0u8; 16384];
        loop {
            let mut n = 0u32;
            let hr = s.Read(buf.as_mut_ptr() as _, buf.len() as u32, Some(&mut n));
            if hr.is_err() || n == 0 || out.len() > 256 * 1024 {
                break;
            }
            out.extend_from_slice(&buf[..n as usize]);
        }
        (out.len() > 60).then(|| format!("data:image/png;base64,{}", base64::engine::general_purpose::STANDARD.encode(out)))
    }

    // Downloads em andamento, para mostrar o progresso e poder cancelar. Só existem na thread principal.
    thread_local! {
        static RUNNING: std::cell::RefCell<std::collections::HashMap<u32, ICoreWebView2DownloadOperation>> = Default::default();
    }

    /// Acompanha o progresso. O começo e o fim chegam por `on_download`, que já deu nome ao arquivo.
    pub fn attach_downloads(wv: &Webview, app: AppHandle) {
        let _ = wv.with_webview(move |pw| unsafe {
            let mut token = 0i64;
            let handler = DownloadStartingEventHandler::create(Box::new(move |_, args| {
                let Some(args) = args else { return Ok(()) };
                let op = args.DownloadOperation()?;
                let Some(id) = crate::download_id(&app, &text(|p| args.ResultFilePath(p))) else { return Ok(()) };
                let (h, mut token) = (app.clone(), 0i64);
                let last = std::cell::Cell::new(None::<std::time::Instant>);
                op.add_BytesReceivedChanged(
                    &BytesReceivedChangedEventHandler::create(Box::new(move |op, _| {
                        let Some(op) = op else { return Ok(()) };
                        if last.get().is_some_and(|t| t.elapsed() < Duration::from_millis(150)) {
                            return Ok(());
                        }
                        last.set(Some(std::time::Instant::now()));
                        let (mut got, mut total) = (0i64, 0i64);
                        op.BytesReceived(&mut got)?;
                        op.TotalBytesToReceive(&mut total)?;
                        crate::on_progress(&h, id, got, total);
                        Ok(())
                    })),
                    &mut token,
                )?;
                op.add_StateChanged(
                    &StateChangedEventHandler::create(Box::new(move |op, _| {
                        let Some(op) = op else { return Ok(()) };
                        let mut s = COREWEBVIEW2_DOWNLOAD_STATE::default();
                        op.State(&mut s)?;
                        if s != COREWEBVIEW2_DOWNLOAD_STATE_IN_PROGRESS {
                            RUNNING.with(|r| r.borrow_mut().remove(&id));
                        }
                        Ok(())
                    })),
                    &mut token,
                )?;
                let mut total = 0i64;
                if op.TotalBytesToReceive(&mut total).is_ok() && total > 0 {
                    crate::on_progress(&app, id, 0, total);
                }
                RUNNING.with(|r| r.borrow_mut().insert(id, op));
                Ok(())
            }));
            let r = pw.controller().CoreWebView2().and_then(|c| c.cast::<ICoreWebView2_4>()).and_then(|c| c.add_DownloadStarting(&handler, &mut token));
            if let Err(e) = r {
                eprintln!("Orla: progresso dos downloads: {e:?}");
            }
        });
    }

    /// O motor ainda está recebendo este arquivo? Só na thread principal.
    pub fn receiving(id: u32) -> bool {
        RUNNING.with(|r| {
            let r = r.borrow();
            let Some(op) = r.get(&id) else { return false };
            let mut s = COREWEBVIEW2_DOWNLOAD_STATE::default();
            // Quando a conexão cai, o estado continua "em andamento" e só o motivo muda.
            let mut why = COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON::default();
            let ok = unsafe { op.State(&mut s).and_then(|_| op.InterruptReason(&mut why)) }.is_ok();
            ok && s == COREWEBVIEW2_DOWNLOAD_STATE_IN_PROGRESS && why == COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_NONE
        })
    }

    pub fn cancel_download(app: &AppHandle, id: u32) {
        let _ = app.run_on_main_thread(move || {
            let op = RUNNING.with(|r| r.borrow_mut().remove(&id));
            if let Some(op) = op {
                let _ = unsafe { op.Cancel() };
            }
        });
    }

    /// Mostra a janela sem tirar a pessoa do que ela está fazendo.
    pub fn show_quietly(w: &tauri::Window) {
        use windows::Win32::UI::WindowsAndMessaging::{ShowWindow, SW_SHOWNOACTIVATE};
        if let Ok(h) = w.hwnd() {
            let _ = unsafe { ShowWindow(windows::Win32::Foundation::HWND(h.0), SW_SHOWNOACTIVATE) };
        }
    }

    /// O Windows abre os links com o Orla?
    pub fn is_default() -> bool {
        use windows::Win32::System::Com::*;
        use windows::Win32::UI::Shell::*;
        unsafe {
            let started = CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok();
            let id = CoCreateInstance::<_, IApplicationAssociationRegistration>(&ApplicationAssociationRegistration, None, CLSCTX_INPROC_SERVER)
                .and_then(|r| r.QueryCurrentDefault(windows::core::w!("https"), AT_URLPROTOCOL, AL_EFFECTIVE))
                .map(take_pwstr);
            if started {
                CoUninitialize();
            }
            id.is_ok_and(|i| i == "Orla.HTML")
        }
    }

    /// Esta é a janela com que a pessoa está mexendo?
    pub fn in_front(w: &tauri::Window) -> bool {
        w.hwnd().is_ok_and(|h| h.0 == unsafe { windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow() }.0)
    }

    pub fn go(wv: &Webview, back: bool) {
        let _ = wv.with_webview(move |pw| unsafe {
            if let Ok(c) = pw.controller().CoreWebView2() {
                let _ = if back { c.GoBack() } else { c.GoForward() };
            }
        });
    }

    /// Janela "Salvar como" do próprio motor (página completa, só HTML ou arquivo único).
    pub fn save_page(wv: &Webview) {
        let _ = wv.with_webview(|pw| unsafe {
            if let Ok(c) = pw.controller().CoreWebView2().and_then(|c| c.cast::<ICoreWebView2_25>()) {
                let _ = c.ShowSaveAsUI(&ShowSaveAsUICompletedHandler::create(Box::new(|_, _| Ok(()))));
            }
        });
    }

    // ---------- Extensões ----------

    pub struct Ext {
        pub id: String,
        pub enabled: bool,
    }

    /// Roda `f` com o perfil das abas e espera a resposta.
    fn with_profile<T: Send + 'static>(
        wv: &Webview,
        f: impl FnOnce(ICoreWebView2Profile7, Sender<Result<T, String>>) -> windows::core::Result<()> + Send + 'static,
    ) -> Result<T, String> {
        let (tx, rx) = channel();
        wv.with_webview(move |pw| unsafe {
            let r = pw
                .controller()
                .CoreWebView2()
                .and_then(|c| c.cast::<ICoreWebView2_13>())
                .and_then(|c| c.Profile())
                .and_then(|p| p.cast::<ICoreWebView2Profile7>())
                .and_then(|p| f(p, tx.clone()));
            if let Err(e) = r {
                let _ = tx.send(Err(e.message()));
            }
        })
        .map_err(|e| e.to_string())?;
        rx.recv_timeout(Duration::from_secs(30)).map_err(|_| "o motor não respondeu".to_string())?
    }

    pub fn ext_list(wv: &Webview) -> Result<Vec<Ext>, String> {
        with_profile(wv, |p, tx| unsafe {
            p.GetBrowserExtensions(&ProfileGetBrowserExtensionsCompletedHandler::create(Box::new(move |_, list| {
                let mut out = vec![];
                if let Some(list) = list {
                    let mut n = 0u32;
                    list.Count(&mut n)?;
                    for i in 0..n {
                        let e = list.GetValueAtIndex(i)?;
                        let mut on = BOOL(0);
                        e.IsEnabled(&mut on)?;
                        out.push(Ext { id: text(|p| e.Id(p)), enabled: on.as_bool() });
                    }
                }
                let _ = tx.send(Ok(out));
                Ok(())
            })))
        })
    }

    pub fn ext_add(wv: &Webview, dir: &std::path::Path) -> Result<(String, String), String> {
        let dir = HSTRING::from(dir);
        with_profile(wv, move |p, tx| unsafe {
            p.AddBrowserExtension(
                &dir,
                &ProfileAddBrowserExtensionCompletedHandler::create(Box::new(move |hr, e| {
                    let _ = tx.send(match (hr, e) {
                        (Ok(()), Some(e)) => Ok((text(|p| e.Id(p)), text(|p| e.Name(p)))),
                        (Err(e), _) => Err(format!("o motor recusou a extensão ({})", e.message())),
                        _ => Err("o motor recusou a extensão".into()),
                    });
                    Ok(())
                })),
            )
        })
    }

    /// `enabled`: Some(liga/desliga) ou None para remover.
    pub fn ext_change(wv: &Webview, id: String, enabled: Option<bool>) -> Result<(), String> {
        with_profile(wv, move |p, tx| unsafe {
            p.GetBrowserExtensions(&ProfileGetBrowserExtensionsCompletedHandler::create(Box::new(move |_, list| {
                if let Some(list) = list {
                    let mut n = 0u32;
                    list.Count(&mut n)?;
                    for i in 0..n {
                        let e = list.GetValueAtIndex(i)?;
                        if text(|p| e.Id(p)) != id {
                            continue;
                        }
                        let tx = tx.clone();
                        let reply = move |hr: windows::core::Result<()>| {
                            let _ = tx.send(hr.map_err(|e| e.message()));
                            Ok(())
                        };
                        return match enabled {
                            Some(on) => e.Enable(on, &BrowserExtensionEnableCompletedHandler::create(Box::new(reply))),
                            None => e.Remove(&BrowserExtensionRemoveCompletedHandler::create(Box::new(reply))),
                        };
                    }
                }
                let _ = tx.send(Err("extensão não encontrada".into()));
                Ok(())
            })))
        })
    }
}

#[cfg(not(windows))]
mod imp {
    use tauri::{AppHandle, Webview};
    pub struct Ext {
        pub id: String,
        pub enabled: bool,
    }
    const NO: &str = "ainda não disponível neste sistema";
    pub fn attach_keys(_: &Webview, _: AppHandle) {}
    pub fn attach_tab(_: &Webview, _: AppHandle, _: u32) {}
    pub fn offer_passwords(_: &Webview) {}
    pub type Env = ();
    pub fn attach_downloads(_: &Webview, _: AppHandle) {}
    pub fn cancel_download(_: &AppHandle, _: u32) {}
    pub fn receiving(_: u32) -> bool {
        true
    }
    pub fn show_quietly(w: &tauri::Window) {
        let _ = w.show();
    }
    pub fn is_default() -> bool {
        false
    }
    pub fn with_env(b: tauri::webview::WebviewBuilder<tauri::Wry>, _: Env) -> tauri::webview::WebviewBuilder<tauri::Wry> {
        b
    }
    pub fn attach_popups(_: &Webview, _: AppHandle, _: bool) {}
    pub fn in_front(w: &tauri::Window) -> bool {
        w.is_focused().unwrap_or(false)
    }
    pub fn attach_ink_key(_: &Webview, _: AppHandle) {}
    pub fn attach_pdf(_: &Webview, _: AppHandle) {}
    pub fn go(wv: &Webview, back: bool) {
        let _ = wv.eval(if back { "history.back()" } else { "history.forward()" });
    }
    pub fn save_page(_: &Webview) {}
    pub fn ext_list(_: &Webview) -> Result<Vec<Ext>, String> {
        Ok(vec![])
    }
    pub fn ext_add(_: &Webview, _: &std::path::Path) -> Result<(String, String), String> {
        Err(NO.into())
    }
    pub fn ext_change(_: &Webview, _: String, _: Option<bool>) -> Result<(), String> {
        Err(NO.into())
    }
}

pub use imp::*;
