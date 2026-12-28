// Interface do Orla. O estado das abas vive no núcleo (Rust); aqui só se desenha e se pede.
{
  const T = window.__TAURI__;
  const { invoke } = T.core;
  const { listen } = T.event;
  const win = T.window.getCurrentWindow();
  const $ = (id) => document.getElementById(id);
  const esc = (s) => String(s ?? "").replace(/[&<>"']/g, (c) => `&#${c.charCodeAt(0)};`);
  const host = (u) => { try { return new URL(u).hostname.replace(/^www\./, ""); } catch { return ""; } };
  const svg = (d) => `<svg viewBox="0 0 24 24" aria-hidden="true"><path d="${d}"/></svg>`;
  const I = {
    book: "M4 6.500c2.7-1.3 5.3-1.3 8 .3 2.7-1.6 5.3-1.6 8-.3v11.500c-2.7-1.3-5.3-1.3-8 .3-2.7-1.6-5.3-1.6-8-.3zM12 6.800v11.5",
    read: "M3.5 14.500a3.5 3.5 0 1 0 7 0 3.5 3.5 0 1 0-7 0M13.5 14.500a3.5 3.5 0 1 0 7 0 3.5 3.5 0 1 0-7 0M10.5 14c.8-.9 2.2-.9 3 0M3.7 13.500L6 7M20.3 13.500L18 7",
    clock: "M12 4a8 8 0 1 0 0 16 8 8 0 0 0 0-16M12 7.500V12l3 2",
    down: "M12 5v9.500M7.8 10.800L12 15l4.2-4.200M5.5 19h13",
    puzzle: "M5 8.500h4a2.2 2.2 0 1 1 4.2 0H17v4a2.2 2.2 0 1 1 0 4.200V20H5z",
    x: "M7 7l10 10M17 7L7 17", edit: "M5 19l.8-3.600L16 5.200l2.8 2.800L8.6 18.200z", folder: "M3.5 7.500a2 2 0 0 1 2-2h4l2 2.200h7a2 2 0 0 1 2 2V17a2 2 0 0 1-2 2h-13a2 2 0 0 1-2-2z",
    plus: "M12 5.500v13M5.5 12h13", arrow: "M9 5l7 7-7 7", back: "M14.5 5.500L8 12l6.5 6.5", person: "M12 12a3.8 3.8 0 1 0 0-7.6 3.8 3.8 0 0 0 0 7.600M5 20c.6-3.7 3.3-5.5 7-5.500s6.4 1.8 7 5.5",
    lock: "M7.5 11h9a1.5 1.5 0 0 1 1.5 1.500v5a1.5 1.5 0 0 1-1.5 1.500h-9A1.5 1.5 0 0 1 6 17.500v-5A1.5 1.5 0 0 1 7.5 11M8.8 11V8.600a3.2 3.2 0 0 1 6.4 0V11",
  };
  const PAGES = [["bookmarks", "Favoritos", I.book], ["reading", "Lista de Leitura", I.read], ["history", "Histórico", I.clock], ["downloads", "Downloads", I.down], ["extensions", "Extensões", I.puzzle]];

  let st = { tabs: [], active: null, panel: false, sidebar: false };
  let conf = {};
  let lib = { bookmarks: [], folders: [], reading: [], top: [], icons: {} };
  let version = "", page = "bookmarks", form = null, folderOpen = null, busy = "", editing = false;
  let hist = { items: [], icons: {} }, query = "", downs = [], exts = null, pending = null;
  const opened = new Set();
  let keys = [], keysOpen = false, imported = null, isDefault = false;

  const active = () => st.tabs.find((t) => t.id === st.active);
  const isWeb = (t) => !!t && /^https?:/.test(t.url);
  const name = (t) => t.title || host(t.url) || (t.url ? t.url : "Página Inicial");
  const saved = (u) => lib.bookmarks.find((b) => b.url === u);

  let toastTimer;
  const toast = (m) => { $("toast").textContent = m; $("toast").classList.add("on"); clearTimeout(toastTimer); toastTimer = setTimeout(() => $("toast").classList.remove("on"), 3200); };
  /** Chama o núcleo; erros viram aviso na tela. */
  const call = (cmd, args) => invoke(cmd, args).catch((e) => { toast(String(e)); return undefined; });
  const act = (n) => call("action", { name: n });

  // Só troca o HTML quando muda: não perde clique nem foco à toa.
  const last = new Map();
  const put = (el, html) => { if (last.get(el) !== html) { last.set(el, html); el.innerHTML = html; } };
  const icon = (url, src, cls = "ic") => src ? `<img class="${cls}" src="${esc(src)}" alt="" draggable="false">` : `<span class="${cls}">${esc((host(url) || "•")[0].toUpperCase())}</span>`;
  const big = (url, src) => src ? `<img src="${esc(src)}" alt="" draggable="false">` : esc((host(url) || "•")[0].toUpperCase());

  // ---------- Barra e abas ----------
  function render() {
    const t = active(), web = !!t?.url && !st.panel;
    document.body.classList.toggle("many", st.tabs.length > 1);
    document.body.classList.toggle("side", st.sidebar);
    document.body.classList.toggle("web", web);
    $("side").classList.toggle("on", st.sidebar);
    put($("tabs"), `<div>${st.tabs.map((t) => `<div class="tab${t.private ? " private" : ""}" role="tab" tabindex="0" draggable="true" data-id="${t.id}" aria-selected="${t.id === st.active}" title="${esc(name(t))}">
      <button class="x" data-close="${t.id}" aria-label="Fechar aba" tabindex="-1">${svg(I.x)}</button>${t.loading ? '<span class="ic spin"></span>' : t.url ? icon(t.url, t.icon) : ""}<span class="t">${esc(name(t))}</span></div>`).join("")}</div>`);
    $("sidebar").hidden = !st.sidebar;
    $("settings").hidden = !st.panel;
    $("start").hidden = web || st.panel;
    $("pen").hidden = !web || !(isWeb(t) || t?.pdf);
    $("pen").classList.toggle("on", !!t?.ink);
    $("key").hidden = !web || !t?.logins;
    if (!t) { $("star").hidden = $("reload").hidden = true; $("back").disabled = $("fwd").disabled = true; return; }
    if (!editing) $("url").value = st.panel ? "" : host(t.url) || (t.pdf ? t.title : t.url);
    $("back").disabled = !t.back; $("fwd").disabled = !t.forward;
    $("reload").classList.toggle("busy", t.loading); $("reload").hidden = !web;
    const http = t.url.startsWith("http:") && !/^(localhost|127\.)/.test(host(t.url));
    put($("state"), !web || editing ? "" : http ? "Não seguro" : t.url.startsWith("https:") ? svg(I.lock) : "");
    $("state").className = http ? "bad" : "";
    $("star").hidden = !web || !isWeb(t);
    $("star").classList.toggle("on", !!saved(t.url));
    count(web ? t.blocked : 0);
    document.title = `${name(t)} · Orla`;
    if (!web) renderHome();
  }
  function count(n) {
    $("shield").hidden = !n; $("count").textContent = n;
    $("shield").title = n === 1 ? "1 rastreador bloqueado" : `${n} rastreadores bloqueados`;
  }

  // ---------- Página inicial ----------
  function renderHome() {
    const t = active();
    const photo = conf.background === "photo" && lib.photo;
    $("start").style.backgroundImage = photo ? `url("${lib.photo}")` : "";
    $("start").classList.toggle("photo", !!photo);
    $("waves").style.display = conf.background === "waves" ? "" : "none";
    if (t?.private) {
      put($("home"), `<div class="priv"><h2>Aba privada</h2><p>O Orla não guarda o histórico nem os cookies desta aba. Downloads e favoritos que você salvar continuam no PC.</p></div>`);
      return;
    }
    if (folderOpen && !lib.folders.includes(folderOpen)) folderOpen = null;
    const marks = lib.bookmarks.filter((b) => b.folder === (folderOpen ?? ""));
    const tile = (b) => `<button class="tile" draggable="true" data-url="${esc(b.url)}" data-mark="${b.id}" title="${esc(b.title)}"><i>${big(b.url, lib.icons[host(b.url)])}</i><span>${esc(b.title)}</span></button>`;
    const folders = folderOpen ? "" : lib.folders.map((f) => `<button class="tile" data-folder="${esc(f)}"><i>${svg(I.folder)}</i><span>${esc(f)}</span></button>`).join("");
    const card = (v) => `<button class="card" data-url="${esc(v.url)}" title="${esc(v.url)}"><i>${big(v.url, lib.icons[host(v.url)])}</i><span><b>${esc(v.title || host(v.url))}</b><small>${esc(host(v.url))}</small></span></button>`;
    put($("home"), `
      <section><h2>${folderOpen ? `<span class="crumb"><button data-folder="" aria-label="Voltar aos favoritos">${svg(I.back)}</button>${esc(folderOpen)}</span>` : "Favoritos"}</h2>
        <div class="tiles">${folders}${marks.map(tile).join("")}<button class="tile" id="h-add"><i>${svg(I.plus)}</i><span>Adicionar</span></button></div></section>
      ${lib.reading.length ? `<section><h2>Lista de Leitura</h2><div class="cards">${lib.reading.slice(0, 6).map(card).join("")}</div></section>` : ""}
      ${lib.top.length ? `<section><h2>Mais visitados</h2><div class="tiles">${lib.top.map((v) => `<button class="tile" data-url="${esc(v.url)}" title="${esc(v.url)}"><i>${big(v.url, lib.icons[host(v.url)])}</i><span class="one">${esc(v.title)}</span></button>`).join("")}</div></section>` : ""}`);
  }

  // ---------- Barra lateral ----------
  const head = (title, buttons = "") => `<div class="lh"><h2>${title}</h2><div>${buttons}</div></div>`;
  const bt = (id, label, cls = "") => `<button class="bt ${cls}" data-b="${id}"${busy === id ? " disabled" : ""}>${label}</button>`;
  const bt2 = (k, id, label) => `<button class="bt" data-${k}="${id}">${label}</button>`;
  const a = (data, label, d) => `<button class="a" ${data} aria-label="${label}" title="${label}">${svg(d)}</button>`;

  function renderSide() {
    if (!st.sidebar) return;
    put($("lists"), PAGES.map(([id, label, d]) => `<button role="tab" data-page="${id}" aria-selected="${id === page}" title="${label}" aria-label="${label}">${svg(d)}</button>`).join(""));
    put($("list"), ({ bookmarks: sideBookmarks, reading: sideReading, history: sideHistory, downloads: sideDownloads, extensions: sideExtensions })[page]());
  }
  function sideBookmarks() {
    const item = (b, inside) => `<div class="it${inside ? " in" : ""}" draggable="true" data-mark="${b.id}">${icon(b.url, lib.icons[host(b.url)])}<button class="go" data-url="${esc(b.url)}" title="${esc(b.url)}"><b>${esc(b.title)}</b></button>${a(`data-edit="${b.id}"`, "Editar", I.edit)}${a(`data-del="${b.id}"`, "Apagar", I.x)}</div>`;
    let f = "";
    if (form?.kind === "mark") f = `<form class="form" id="f-mark"><label>Nome<input class="in-t" name="title" value="${esc(form.title)}"></label><label>Endereço<input class="in-t" name="url" value="${esc(form.url)}" placeholder="exemplo.com" required></label>
      <label>Pasta<select name="folder"><option value="">Favoritos</option>${lib.folders.map((x) => `<option${x === form.folder ? " selected" : ""}>${esc(x)}</option>`).join("")}</select></label>
      <div class="bts">${form.id ? bt("mark-del", "Apagar", "red") : ""}${bt("form-x", "Cancelar")}<button class="bt go1">Salvar</button></div></form>`;
    if (form?.kind === "folder") f = `<form class="form" id="f-folder"><label>Nome da pasta<input class="in-t" name="name" value="${esc(form.from ?? "")}" required maxlength="60"></label><div class="bts">${bt("form-x", "Cancelar")}<button class="bt go1">${form.from ? "Renomear" : "Criar"}</button></div></form>`;
    const folder = (x) => {
      const on = opened.has(x), kids = lib.bookmarks.filter((b) => b.folder === x);
      return `<div class="it${on ? " open" : ""}" data-into="${esc(x)}"><svg class="arrow" viewBox="0 0 24 24"><path d="${I.arrow}"/></svg>${svg(I.folder)}<button class="go" data-open="${esc(x)}" aria-expanded="${on}"><b>${esc(x)}</b></button>${a(`data-ren="${esc(x)}"`, "Renomear", I.edit)}${a(`data-fdel="${esc(x)}"`, "Apagar pasta (os favoritos ficam)", I.x)}</div>${on ? kids.map((b) => item(b, true)).join("") || '<p class="none it in">Pasta vazia. Arraste favoritos para cá.</p>' : ""}`;
    };
    return head("Favoritos", bt("mark-new", "Novo") + bt("folder-new", "Pasta")) + f + lib.folders.map(folder).join("") + lib.bookmarks.filter((b) => !b.folder).map((b) => item(b)).join("") + (lib.bookmarks.length ? "" : '<p class="none">Nenhum favorito ainda. Abra um site e clique na estrela.</p>');
  }
  const sideReading = () => head("Lista de Leitura", bt("read-add", "Adicionar página")) + (lib.reading.map((v) => `<div class="it">${icon(v.url, lib.icons[host(v.url)])}<button class="go" data-url="${esc(v.url)}"><b>${esc(v.title || host(v.url))}</b><small>${esc(host(v.url))}</small></button>${a(`data-rdel="${esc(v.url)}"`, "Remover", I.x)}</div>`).join("") || '<p class="none">Guarde aqui páginas para ler depois.</p>');
  function sideHistory() {
    const day = (s) => { if (!s) return "Antes"; const d = new Date(s * 1000), n = new Date(); n.setHours(0, 0, 0, 0); return d >= n ? "Hoje" : d >= n - 864e5 ? "Ontem" : d.toLocaleDateString("pt-BR", { weekday: "long", day: "numeric", month: "long" }); };
    let prev = "";
    const rows = hist.items.map((v) => { const d = day(v.last), h = d === prev ? "" : `<h3>${esc(d)}</h3>`; prev = d; return `${h}<div class="it">${icon(v.url, hist.icons[host(v.url)])}<button class="go" data-url="${esc(v.url)}" title="${esc(v.url)}"><b>${esc(v.title || v.url)}</b><small>${esc(host(v.url))}</small></button>${a(`data-hdel="${esc(v.url)}"`, "Apagar", I.x)}</div>`; }).join("");
    return head("Histórico", bt("hist-clear", busy === "sure" ? "Confirmar" : "Limpar", "red")) + `<input class="in-t" id="q" type="search" placeholder="Buscar no histórico" aria-label="Buscar no histórico"><div id="rows">${rows || '<p class="none">Nada por aqui.</p>'}</div>`;
  }
  const STATE = { active: "Baixando…", done: "Concluído", failed: "Não foi concluído", canceled: "Cancelado" };
  const size = (n) => n < 1e6 ? `${Math.ceil(n / 1e3)} KB` : n < 1e9 ? `${(n / 1e6).toLocaleString("pt-BR", { maximumFractionDigits: 1 })} MB` : `${(n / 1e9).toLocaleString("pt-BR", { maximumFractionDigits: 2 })} GB`;
  const OK = "M4.5 12a7.5 7.5 0 1 0 15 0 7.5 7.5 0 1 0-15 0M8.5 12.300l2.5 2.500 4.500-5", BAD = "M4.5 12a7.5 7.5 0 1 0 15 0 7.5 7.5 0 1 0-15 0M12 8v4.500M12 15.600v.1";
  const downText = (d) => d.state === "active" ? (d.total ? `${Math.floor(d.got / d.total * 100)}% · ${size(d.got)} de ${size(d.total)}` : d.got ? `Baixando · ${size(d.got)}` : STATE.active) : `${STATE[d.state]}${d.state === "done" && d.got ? ` · ${size(d.got)}` : ""}${host(d.url) ? ` · ${esc(host(d.url))}` : ""}`;
  const sideDownloads = () => head("Downloads", downs.length ? bt("down-clear", "Limpar lista") : "") + (downs.map((d) => `<div class="it">${d.state === "active" ? '<span class="ic spin"></span>' : svg(d.state === "done" ? OK : BAD).replace("<svg", `<svg class="${d.state === "done" ? "good" : "fail"}"`)}<button class="go" data-file="${d.id}"${d.state === "done" ? "" : " disabled"} title="${esc(d.path)}"><b>${esc(d.name)}</b><small>${downText(d)}</small>${d.state === "active" && d.total ? `<span class="pb"><i style="width:${(d.got / d.total * 100).toFixed(1)}%"></i></span>` : ""}</button>${d.state === "done" ? a(`data-show="${d.id}"`, "Mostrar na pasta", I.folder) : d.state === "active" ? a(`data-stop="${d.id}"`, "Cancelar", I.x) : ""}</div>`).join("") || '<p class="none">Os arquivos que você baixar aparecem aqui e ficam na pasta Downloads do PC.</p>');
  function sideExtensions() {
    let f = `<form class="form" id="f-ext"><label>Link da extensão na Chrome Web Store<input class="in-t" name="link" placeholder="https://chromewebstore.google.com/detail/…"></label><div class="bts">${bt("ext-shop", "Abrir a loja")}<button class="bt go1"${busy === "ext" ? " disabled" : ""}>${busy === "ext" ? "Baixando…" : "Continuar"}</button></div></form>`;
    if (pending) f = `<div class="form"><p><b>Instalar “${esc(pending.name)}” ${esc(pending.version)}?</b></p>${pending.asks.length ? `<p>Ela vai poder:</p><ul>${pending.asks.map((x) => `<li>${esc(x)}</li>`).join("")}</ul>` : "<p>Ela não pede acesso especial.</p>"}<div class="bts">${bt("ext-no", "Cancelar")}${bt("ext-yes", busy === "ext-yes" ? "Instalando…" : "Instalar", "go1")}</div></div>`;
    const rows = (exts ?? []).map((e) => `<div class="it">${svg(I.puzzle)}<button class="go" data-eopen="${esc(e.id)}"><b>${esc(e.name)}</b><small>Versão ${esc(e.version)}</small></button>${a(`data-edel="${esc(e.id)}"`, "Remover", I.x)}<input type="checkbox" class="sw" data-eon="${esc(e.id)}" aria-label="Ligar ${esc(e.name)}"${e.enabled ? " checked" : ""}></div>`).join("");
    return head("Extensões", bt("ext-dir", "Usar pasta")) + f + (rows || `<p class="none">${exts ? "Nenhuma extensão instalada." : "Carregando…"}</p>`);
  }
  async function show(p) {
    page = p; busy = "";
    if (p !== "bookmarks") form = null;
    if (p === "history") hist = (await call("history_get", { query })) ?? hist;
    if (p === "downloads") { downs = (await call("downloads_get")) ?? downs; $("down").classList.remove("new"); }
    if (p === "extensions") { renderSide(); exts = (await call("ext_list")) ?? []; }
    renderSide();
    if (p === "history" && $("q")) $("q").value = query;
  }
  async function editMark(m) {
    form = { kind: "mark", id: null, title: "", url: "", folder: folderOpen ?? "", ...m };
    page = "bookmarks";
    if (!st.sidebar) await call("sidebar", { open: true });
    renderSide();
    const i = $("list").querySelector("[name=title]"); i?.focus(); i?.select();
  }
  const markPage = () => { const t = active(); if (isWeb(t)) editMark(saved(t.url) ?? { title: t.title, url: t.url }); };

  // ---------- Configurações ----------
  function renderSettings() {
    const sw = (k, label) => `<label class="row"><span>${label}</span><input type="checkbox" class="sw" data-set="${k}"${conf[k] ? " checked" : ""}></label>`;
    const seg = (k, opts) => `<div class="seg" role="radiogroup">${opts.map(([v, l]) => `<button role="radio" data-seg="${k}" data-v="${v}" aria-checked="${conf[k] === v}">${l}</button>`).join("")}</div>`;
    const opt = [["google", "Google"], ["duckduckgo", "DuckDuckGo"], ["brave", "Brave Search"], ["bing", "Bing"], ["startpage", "Startpage"]].map(([v, l]) => `<option value="${v}"${conf.search === v ? " selected" : ""}>${l}</option>`).join("");
    put($("settings"), `<div class="sheet"><h1>Configurações ${bt("set-ok", "OK", "go1")}</h1>
      <h2>Geral</h2><div class="group"><div class="row"><span>${isDefault ? "O Orla é o navegador padrão" : "Navegador padrão"}</span>${isDefault ? "" : bt("default", "Tornar padrão", "go1")}</div><label class="row"><span>Buscador</span><select data-set="search">${opt}</select></label>
        <label class="row"><span>Nova aba abre</span><input class="in-t" data-set="home" value="${esc(conf.home)}" placeholder="Página inicial do Orla" spellcheck="false"></label>${sw("restore", "Reabrir as abas da última vez")}</div>
      <h2>Aparência</h2><div class="group"><div class="row"><span>Tema</span>${seg("theme", [["light", "Claro"], ["dark", "Escuro"], ["system", "Sistema"]])}</div>
        <div class="row"><span>Fundo da página inicial</span><div class="bts">${seg("background", [["waves", "Orla"], ["plain", "Liso"], ["photo", "Foto"]])}${conf.background === "photo" ? bt("photo", "Trocar") : ""}</div></div></div>
      <h2>Privacidade</h2><div class="group">${sw("blockTrackers", "Bloquear rastreadores e anúncios")}${sw("strictTracking", "Bloqueio estrito")}${sw("sendGpc", "Pedir aos sites para não vender meus dados")}</div>
      <h2>Senhas</h2><div class="group"><div class="row"><span>${keys.length ? `${keys.length} ${keys.length === 1 ? "senha guardada" : "senhas guardadas"}` : "Trazer do Brave, Chrome ou Edge (arquivo CSV)"}</span><div class="bts">${keys.length ? bt("keys", keysOpen ? "Esconder" : "Ver contas") : ""}${bt("pass-in", "Importar")}</div></div>
        ${imported ? `<div class="row"><span>“${esc(imported)}” ainda está no PC e mostra as senhas para quem abrir</span>${bt("pass-file", busy === "pass-file?" ? "Confirmar" : "Apagar arquivo", "red")}</div>` : ""}
        ${keysOpen ? `<div class="keys">${keys.map((k) => `<div class="it">${icon(k.site, lib.icons[host(k.site)])}<span class="go"><b>${esc(host(k.site))}</b><small>${esc(k.user || "sem usuário")}</small></span>${bt2("kcopy", k.id, "Copiar senha")}${a(`data-kdel="${k.id}"`, "Apagar", I.x)}</div>`).join("")}</div>
        <div class="row"><span>Todas as senhas importadas</span>${bt("keys-del", busy === "keys-del?" ? "Confirmar" : "Apagar", "red")}</div>` : ""}</div>
      <h2>Dados</h2><div class="group">${lib.brave ? `<div class="row"><span>Favoritos e histórico do Brave</span>${bt("brave", "Importar")}</div>` : ""}
        <div class="row"><span>Histórico</span>${bt("set-hist", busy === "set-hist?" ? "Confirmar" : "Apagar", "red")}</div><div class="row"><span>Cookies e cache (sai das contas)</span>${bt("set-sites", busy === "set-sites?" ? "Confirmar" : "Apagar", "red")}</div></div>
      <h2>Orla ${esc(version)}</h2></div>`);
  }
  const dark = matchMedia("(prefers-color-scheme: dark)");
  function applyConf() {
    document.documentElement.dataset.theme = conf.theme === "dark" || (conf.theme === "system" && dark.matches) ? "dark" : "light";
    put($("me"), conf.photo ? `<img src="${esc(conf.photo)}" alt="" referrerpolicy="no-referrer">` : svg(I.person));
    $("me").title = conf.photo ? "Conta Google" : "Entrar com o Google";
    renderSettings();
    renderHome();
  }
  dark.onchange = applyConf;
  const set = (k, v) => call("settings_set", { value: { ...conf, [k]: v } });
  /** Primeiro clique pergunta, o segundo faz. */
  const sure = (id, draw, go) => { if (busy === id) { busy = ""; go(); } else { busy = id; setTimeout(() => { if (busy === id) { busy = ""; draw(); } }, 4000); } draw(); };

  const B = {
    "mark-new": () => editMark({}), "folder-new": () => { form = { kind: "folder" }; renderSide(); $("list").querySelector("[name=name]").focus(); },
    "form-x": () => { form = null; renderSide(); }, "mark-del": () => { const { id } = form; form = null; call("bookmark_delete", { id }); },
    "read-add": () => act("reading"), "down-clear": () => call("downloads_clear"),
    "hist-clear": () => sure("sure", renderSide, () => call("history_clear")),
    "ext-shop": () => call("tab_new", { url: "https://chromewebstore.google.com/category/extensions?hl=pt-BR" }),
    "ext-dir": async () => { pending = (await call("ext_folder", {})) ?? null; renderSide(); },
    "ext-no": () => { pending = null; call("ext_cancel"); renderSide(); },
    "ext-yes": async () => { busy = "ext-yes"; renderSide(); const n = pending.name; const r = await call("ext_install"); pending = null; busy = ""; if (r !== undefined) toast(`${n} instalada`); show("extensions"); },
    default: async () => { if ((await call("default_set")) !== undefined) toast("Na tela do Windows, clique em Definir padrão"); },
    keys: () => { keysOpen = !keysOpen; renderSettings(); },
    "pass-in": async () => { const r = await call("pass_import"); if (!r) return; imported = r.file; await loadKeys(); toast(`${r.added} ${r.added === 1 ? "senha importada" : "senhas importadas"}${r.skipped ? ` · ${r.skipped} de apps ou vazias ficaram de fora` : ""}`); },
    "pass-file": () => sure("pass-file?", renderSettings, async () => { if ((await call("pass_forget_file")) !== undefined) { imported = null; toast("Arquivo apagado"); } renderSettings(); }),
    "keys-del": () => sure("keys-del?", renderSettings, async () => { await call("pass_delete", { id: null }); keysOpen = false; loadKeys(); }),
    "set-ok": () => call("panel", { open: false }), photo: () => call("pick_photo"),
    brave: async () => { if ((await call("import_brave")) !== undefined) toast("Favoritos e histórico atualizados"); },
    "set-hist": () => sure("set-hist?", renderSettings, async () => { await call("history_clear"); toast("Histórico apagado"); }),
    "set-sites": () => sure("set-sites?", renderSettings, async () => { await call("clear_sites"); toast("Cookies e cache apagados"); }),
  };

  // ---------- Cliques ----------
  document.addEventListener("click", async (e) => {
    const el = e.target.closest("button"), d = el?.dataset;
    if (!$("ctx").contains(e.target)) $("ctx").hidden = true;
    if (!el) return;
    if (d.b) { e.preventDefault(); B[d.b](); }
    else if (d.do) act(d.do);
    else if (d.close) call("tab_close", { id: +d.close });
    else if (d.url) (e.ctrlKey ? call("tab_new", { url: d.url }) : call("go", { input: d.url }));
    else if (d.folder !== undefined) { folderOpen = d.folder || null; renderHome(); }
    else if (d.page) show(d.page);
    else if (d.open) { opened.has(d.open) ? opened.delete(d.open) : opened.add(d.open); renderSide(); }
    else if (d.edit) editMark(lib.bookmarks.find((b) => b.id === +d.edit));
    else if (d.del) call("bookmark_delete", { id: +d.del });
    else if (d.ren) { form = { kind: "folder", from: d.ren }; renderSide(); $("list").querySelector("[name=name]").select(); }
    else if (d.fdel) call("folder_delete", { name: d.fdel });
    else if (d.rdel) call("reading_delete", { url: d.rdel });
    else if (d.hdel) call("history_delete", { url: d.hdel });
    else if (d.file) call("download_open", { id: +d.file, folder: false });
    else if (d.stop) call("download_cancel", { id: +d.stop });
    else if (d.show) call("download_open", { id: +d.show, folder: true });
    else if (d.kcopy) { if ((await call("pass_copy", { id: +d.kcopy })) !== undefined) toast("Senha copiada"); }
    else if (d.kdel) { const k = `kdel${d.kdel}`; if (busy !== k) { busy = k; toast("Clique de novo para apagar esta senha"); setTimeout(() => { if (busy === k) busy = ""; }, 4000); } else { busy = ""; await call("pass_delete", { id: +d.kdel }); loadKeys(); } }
    else if (d.eopen) call("ext_open", { id: d.eopen });
    else if (d.edel) { await call("ext_remove", { id: d.edel }); show("extensions"); }
    else if (d.seg) { if (d.seg === "background" && d.v === "photo" && !lib.photo) call("pick_photo"); else set(d.seg, d.v); }
    else if (el.id === "h-add") editMark({});
  });
  document.addEventListener("change", async (e) => {
    const { set: k, eon } = e.target.dataset;
    if (eon) { await call("ext_toggle", { id: eon, on: e.target.checked }); show("extensions"); }
    if (!k) return;
    let v = e.target.type === "checkbox" ? e.target.checked : e.target.value.trim();
    if (k === "home" && v && !/^https?:\/\//i.test(v)) v = `https://${v}`;
    set(k, v);
  });
  document.addEventListener("submit", async (e) => {
    e.preventDefault();
    const v = Object.fromEntries(new FormData(e.target));
    if (e.target.id === "f-mark") { const r = await call("bookmark_save", { id: form.id, ...v }); if (r !== undefined) { form = null; if (v.folder) opened.add(v.folder); renderSide(); } }
    if (e.target.id === "f-folder") { const from = form.from; form = null; await (from ? call("folder_rename", { from, to: v.name }) : call("folder_add", v)); renderSide(); }
    if (e.target.id === "f-ext") { busy = "ext"; renderSide(); const p = await call("ext_store", { link: v.link || active()?.url || "" }); busy = ""; pending = p ?? null; renderSide(); }
  });
  let qTimer;
  document.addEventListener("input", (e) => {
    if (e.target.id !== "q") return;
    query = e.target.value; clearTimeout(qTimer);
    qTimer = setTimeout(async () => { hist = (await call("history_get", { query })) ?? hist; const tmp = document.createElement("div"); tmp.innerHTML = sideHistory(); if ($("rows")) $("rows").innerHTML = tmp.querySelector("#rows").innerHTML; last.delete($("list")); }, 120);
  });

  $("tabs").addEventListener("mousedown", (e) => { const t = e.target.closest(".tab"); if (!t || e.target.closest(".x")) return; if (e.button === 0) call("tab_select", { id: +t.dataset.id }); if (e.button === 1) { e.preventDefault(); call("tab_close", { id: +t.dataset.id }); } });
  $("tabs").addEventListener("keydown", (e) => { const t = e.target.closest(".tab"); if (t && (e.key === "Enter" || e.key === " ")) call("tab_select", { id: +t.dataset.id }); });
  $("side").onclick = () => call("sidebar", { open: !st.sidebar });
  $("star").onclick = markPage;
  $("shield").onclick = () => act("settings");
  $("down").onclick = async () => { if (st.sidebar && page === "downloads") return call("sidebar", { open: false }); await call("sidebar", { open: true }); show("downloads"); };
  $("reload").onclick = () => act($("reload").classList.contains("busy") ? "stop" : "reload");
  const menu = (el, kind) => { const r = el.getBoundingClientRect(); call("menu", { kind, x: r.right + 3, y: r.bottom + 9 }); };
  $("more").onclick = () => menu($("more"), "main");
  $("key").onclick = () => menu($("key"), "logins");
  $("me").onclick = () => (conf.photo ? menu($("me"), "account") : act("google-account"));
  $("w-close").onclick = () => win.close(); $("w-min").onclick = () => win.minimize(); $("w-max").onclick = () => win.toggleMaximize();

  // ---------- Arrastar favoritos e abas ----------
  let drag = null;
  const clearOver = () => document.querySelectorAll(".over, .into").forEach((x) => x.classList.remove("over", "into"));
  const target = (e) => { const x = e.target.closest(drag?.tab ? ".tab" : "[data-mark], [data-into], [data-folder]"); return x && +(x.dataset.mark ?? x.dataset.id ?? -1) !== (drag?.mark ?? drag?.tab) ? x : null; };
  document.addEventListener("dragstart", (e) => { const x = e.target.closest?.("[data-mark], .tab"); if (!x) return; drag = x.dataset.mark ? { mark: +x.dataset.mark } : { tab: +x.dataset.id }; e.dataTransfer.effectAllowed = "move"; e.dataTransfer.setData("text/plain", ""); });
  document.addEventListener("dragover", (e) => { if (!drag) return; clearOver(); const x = target(e); if (x) { e.preventDefault(); x.classList.add(x.dataset.into ? "into" : "over"); } });
  document.addEventListener("drop", (e) => {
    const x = drag && target(e); clearOver();
    if (x) {
      e.preventDefault();
      if (drag.tab) call("tab_move", { id: drag.tab, to: st.tabs.findIndex((t) => t.id === +x.dataset.id) });
      else if (x.dataset.mark) { const b = lib.bookmarks.find((m) => m.id === +x.dataset.mark); call("bookmark_move", { id: drag.mark, folder: b.folder, before: b.id }); }
      else call("bookmark_move", { id: drag.mark, folder: x.dataset.into ?? x.dataset.folder, before: null });
    }
    drag = null;
  });
  document.addEventListener("dragend", () => { drag = null; clearOver(); });

  // Clique direito nos favoritos
  document.addEventListener("contextmenu", (e) => {
    if (e.target.closest("input")) return;
    e.preventDefault();
    const m = e.target.closest("[data-mark]"), b = m && lib.bookmarks.find((x) => x.id === +m.dataset.mark);
    const f = e.target.closest("[data-folder], [data-into]"), fn = f?.dataset.folder || f?.dataset.into, u = e.target.closest("[data-url]")?.dataset.url;
    const list = b ? [["Abrir em nova aba", () => call("tab_new", { url: b.url })], ["Editar…", () => editMark(b)], ["Apagar", () => call("bookmark_delete", { id: b.id })]]
      : fn ? [["Renomear pasta…", async () => { if (!st.sidebar) await call("sidebar", { open: true }); page = "bookmarks"; form = { kind: "folder", from: fn }; renderSide(); }], ["Apagar pasta (os favoritos ficam)", () => call("folder_delete", { name: fn })]]
      : u ? [["Abrir em nova aba", () => call("tab_new", { url: u })], ["Adicionar aos favoritos…", () => editMark({ url: u, title: host(u) })]] : null;
    if (!list) { $("ctx").hidden = true; return; }
    const c = $("ctx"); c.innerHTML = list.map(([l], i) => `<button role="menuitem" data-i="${i}">${l}</button>`).join(""); c.hidden = false;
    c.style.left = `${Math.min(e.clientX, innerWidth - c.offsetWidth - 8)}px`; c.style.top = `${Math.min(e.clientY, innerHeight - c.offsetHeight - 8)}px`;
    c.onclick = (ev) => { const i = ev.target.dataset.i; if (i) { c.hidden = true; list[i][1](); } };
  });

  // ---------- Endereço ----------
  const url = $("url");
  url.onfocus = () => { editing = true; const t = active(); if (t && !st.panel) url.value = t.url; render(); setTimeout(() => editing && url.select()); };
  url.onblur = () => { editing = false; render(); };
  $("addr").addEventListener("submit", () => { const input = url.value.trim(); if (!input) return; editing = false; url.blur(); call("go", { input }); });
  url.onkeydown = (e) => { if (e.key === "Escape") { editing = false; url.blur(); } };
  let asked = 0;
  url.oninput = async (e) => {
    const typed = url.value, n = ++asked;
    if (!e.inputType?.startsWith("insert") || url.selectionEnd !== typed.length) return;
    const hit = await invoke("suggest", { input: typed }).catch(() => null);
    const bare = typed.replace(/^https?:\/\//i, "").replace(/^www\./i, "");
    if (n !== asked || url.value !== typed || !hit?.toLowerCase().startsWith(bare.toLowerCase())) return;
    url.value = typed + hit.slice(bare.length);
    url.setSelectionRange(typed.length, url.value.length);
  };
  addEventListener("keydown", (e) => { if (e.key !== "Escape" || e.target === url) return; if (!$("ctx").hidden) $("ctx").hidden = true; else if (form) B["form-x"](); else if (st.panel) B["set-ok"](); });

  // ---------- Avisos do núcleo ----------
  const ears = [];
  const on = (name, f) => ears.push(listen(name, f));
  let heard = false;
  const loadLib = async () => { lib = (await call("library_get")) ?? lib; if (page === "history" && st.sidebar) hist = (await call("history_get", { query })) ?? hist; render(); renderHome(); renderSide(); renderSettings(); if ($("q")) $("q").value = query; };
  const loadDefault = async () => { const v = await invoke("default_get").catch(() => isDefault); if (v !== isDefault) { isDefault = v; renderSettings(); } };
  addEventListener("focus", loadDefault);
  const loadKeys = async () => { keys = (await call("pass_list")) ?? keys; renderSettings(); };
  const home = () => active() && !active().url;
  on("tabs", ({ payload }) => { heard = true; const was = st, wasHome = home(); st = payload; render(); if (st.sidebar !== was.sidebar) (st.sidebar ? show(page) : (form = null)); if (home() && !wasHome) { folderOpen = null; loadLib(); } });
  on("blocked", ({ payload: [id, n] }) => { const t = st.tabs.find((t) => t.id === id); if (t) { t.blocked = n; if (id === st.active && !st.panel) count(n); } });
  on("library", loadLib);
  let okTimer;
  on("downloads", async () => {
    const was = new Map(downs.map((d) => [d.id, d.state])), b = $("down");
    downs = (await call("downloads_get")) ?? downs;
    const run = downs.filter((d) => d.state === "active"), known = run.length > 0 && run.every((d) => d.total);
    b.classList.toggle("busy", run.length > 0); b.classList.toggle("any", run.length > 0 && !known);
    b.style.setProperty("--p", known ? run.reduce((n, d) => n + d.got, 0) / run.reduce((n, d) => n + d.total, 0) : 0);
    if (downs.some((d) => d.state === "done" && was.get(d.id) !== "done")) {
      if (!(st.sidebar && page === "downloads")) b.classList.add("new");
      if (!run.length) { b.classList.remove("ok"); void b.offsetWidth; b.classList.add("ok"); clearTimeout(okTimer); okTimer = setTimeout(() => b.classList.remove("ok"), 3500); }
    }
    if (page === "downloads") renderSide();
  });
  on("settings", ({ payload }) => { conf = payload; applyConf(); });
  on("toast", ({ payload }) => toast(payload));
  on("ask", async ({ payload: w }) => {
    if (w === "address" || w === "start") { url.focus(); url.select(); }
    else if (w === "bookmark") markPage();
    else if (w.startsWith("show-")) show(w.slice(5));
  });

  // Primeiro escuta, depois pede o estado: um aviso que chegue no meio vale mais que a resposta.
  Promise.all(ears).then(() => invoke("ui_ready")).then((b) => {
    if (!heard || !st.tabs.length) st = b.state;
    conf = b.settings; version = b.version;
    invoke("downloads_get").then((d) => { downs = d; });
    applyConf(); render(); loadKeys(); loadDefault();
    loadLib().then(() => { if (st.sidebar) show(page); if (home()) url.focus(); });
  });
}
