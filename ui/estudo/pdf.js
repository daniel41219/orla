// Leitor de PDF do Orla: ler, escrever, grifar, buscar e rascunhar. Tudo é salvo sozinho no computador.
// Nitidez: em telas comuns, desenha com o dobro de pontos e reduz (letras e scans ficam lisos).
{
  const real = Object.getOwnPropertyDescriptor(window, "devicePixelRatio").get.bind(window);
  Object.defineProperty(window, "devicePixelRatio", { configurable: true, get: () => Math.max(2, real()) });
  // O PDF.js desliga a suavização ao ampliar imagens, e apostilas escaneadas ficam em "escadinha".
  for (const C of [CanvasRenderingContext2D, OffscreenCanvasRenderingContext2D]) {
    const on = Object.getOwnPropertyDescriptor(C.prototype, "imageSmoothingEnabled");
    Object.defineProperty(C.prototype, "imageSmoothingEnabled", { configurable: true, get: on.get, set() { on.set.call(this, true); } });
  }
  const get = HTMLCanvasElement.prototype.getContext;
  HTMLCanvasElement.prototype.getContext = function (...a) {
    const c = get.apply(this, a);
    if (c && a[0] === "2d") c.imageSmoothingQuality = "high";
    return c;
  };
}
import * as pdfjs from "./lib/pdf.mjs";
globalThis.pdfjsLib = pdfjs;
const { PDFViewer, EventBus, PDFLinkService, PDFFindController } = await import("./lib/pdf_viewer.mjs");

const $ = (id) => document.getElementById(id);
const root = document.documentElement, body = document.body;
const doc = new URLSearchParams(location.search).get("d");
const api = async (what, extra = "", init) => {
  const r = await fetch(`/api/${what}?d=${doc}${extra}`, init);
  if (!r.ok) throw new Error((await r.text()) || r.status);
  return r;
};
const at = (p) => new URL(`lib/${p}`, location.href).href;
let msgTimer;
const say = (t, ms = 3200) => { $("msg").textContent = t; $("msg").classList.add("on"); clearTimeout(msgTimer); if (ms) msgTimer = setTimeout(() => $("msg").classList.remove("on"), ms); };

let meta;
try { meta = await (await api("meta")).json(); } catch (e) { say(e.message, 0); throw e; }
$("msg").classList.remove("on");
document.title = meta.name;
root.classList.toggle("dark", meta.dark ?? matchMedia("(prefers-color-scheme: dark)").matches);
const store = (k, v) => { try { if (v === undefined) return JSON.parse(localStorage.getItem(k)); localStorage.setItem(k, JSON.stringify(v)); } catch { return null; } };

// ---------- Documento ----------
pdfjs.GlobalWorkerOptions.workerSrc = at("pdf.worker.mjs");
class Pieces extends pdfjs.PDFDataRangeTransport {
  requestDataRange(from, to) {
    api("bytes", `&from=${from}&to=${to}`).then((r) => r.arrayBuffer()).then((b) => this.onDataRange(from, new Uint8Array(b)), () => say("Não consegui ler o arquivo. Ele foi movido?"));
  }
}
const open = (password) => pdfjs.getDocument({
  range: new Pieces(meta.size, null), disableAutoFetch: true, disableStream: true, rangeChunkSize: 262144, password,
  cMapUrl: at("cmaps/"), standardFontDataUrl: at("standard_fonts/"), wasmUrl: at("wasm/"), iccUrl: at("iccs/"), isEvalSupported: false,
}).promise;

const bus = new EventBus();
const links = new PDFLinkService({ eventBus: bus, externalLinkTarget: 2 });
const finder = new PDFFindController({ eventBus: bus, linkService: links });
const view = new PDFViewer({ container: $("box"), viewer: $("viewer"), eventBus: bus, linkService: links, findController: finder, annotationEditorMode: -1, removePageBorders: true, maxCanvasPixels: 2 ** 24, capCanvasAreaFactor: -1 });
links.setViewer(view);

let pdf, password;
for (;;) {
  try { pdf = await open(password); break; } catch (e) {
    if (e.name !== "PasswordException") { say(`Não consegui abrir este PDF: ${e.message}`, 0); throw e; }
    password = prompt(password ? "Senha incorreta. Tente de novo:" : "Este PDF tem senha:");
    if (password === null) { say("PDF protegido por senha", 0); throw e; }
  }
}

// ---------- Anotações ----------
const notes = new Ink.Notes(meta.notes?.items ?? [], (changed) => { save(); for (const g of new Set(changed.map((s) => s.g))) repaint(g); });
let saveTimer, saving = Promise.resolve();
const flush = () => {
  clearTimeout(saveTimer);
  saveTimer = 0;
  const data = JSON.stringify({ v: 1, page: view.currentPageNumber, pages: pdf.numPages, items: notes.items });
  saving = saving.then(() => api("save", "", { method: "POST", body: data })).catch(() => say("Não consegui salvar as anotações"));
  return saving;
};
const save = () => { clearTimeout(saveTimer); saveTimer = setTimeout(flush, 350); };
addEventListener("visibilitychange", () => saveTimer && flush());
addEventListener("pagehide", () => saveTimer && flush());

const layers = new Map(); // página -> { el, base, live, u }
const context = (c, w, h, k) => {
  const dpr = Math.min(devicePixelRatio, 4096 / Math.max(w, h));
  c.width = Math.round(w * dpr);
  c.height = Math.round(h * dpr);
  const x = c.getContext("2d");
  x.scale(dpr * k, dpr * k);
  return x;
};
const wipe = (x) => { x.save(); x.resetTransform(); x.clearRect(0, 0, x.canvas.width, x.canvas.height); x.restore(); };

function layer(pv) {
  const n = pv.id;
  layers.get(n)?.el.remove();
  for (const [k, l] of layers) if (!l.el.isConnected) layers.delete(k);
  const w = pv.div.clientWidth, h = pv.div.clientHeight, u = w / (pv.viewport.width / pv.viewport.scale);
  const el = document.createElement("div");
  el.className = "ink";
  const b = document.createElement("canvas"), v = document.createElement("canvas");
  el.append(b, v);
  pv.div.append(el);
  // As telas da caneta só ganham memória quando há o que desenhar.
  b.width = b.height = v.width = v.height = 1;
  const l = { el, u, base: null, live: null, paper: (k) => (l[k] ??= context(k === "base" ? b : v, w, h, u)), rest: () => { l.live = null; v.width = v.height = 1; } };
  layers.set(n, l);
  Ink.bind(el, pen(l, n, (e) => { const r = el.getBoundingClientRect(); return [(e.clientX - r.left) / u, (e.clientY - r.top) / u, u]; }, (dx, dy) => $("box").scrollBy(dx, dy)));
  repaint(n);
}

/** Comportamento da caneta, igual na página e no rascunho. */
function pen(l, g, point, pan) {
  let gone = [];
  return {
    point, pan, tool: dock_tool, group: () => g,
    start(e, t) {
      hidePop();
      if (t.k !== "n") return true;
      if (g !== "r") addNote(g, ...point(e));
      return false;
    },
    live(s, from) { const x = l.paper("live"); if (from <= 1) wipe(x); Ink.draw(x, s, from || 1, true); },
    end(s) { notes.change([s]); l.rest(); },
    erase(x, y, u) {
      const hit = notes.of(g).filter((s) => !gone.includes(s) && Ink.near(s, x, y, 6 / u));
      if (hit.length) { gone.push(...hit); repaint(g, gone); }
    },
    eraseEnd() { const d = gone; gone = []; notes.change([], d); },
  };
}

function repaint(g, except = []) {
  if (g === "r") return paintPad(except);
  const l = layers.get(g);
  if (!l) return;
  const items = notes.of(g).filter((s) => !except.includes(s));
  if (l.base) wipe(l.base);
  if (items.some((s) => s.k !== "n")) l.paper("base");
  // Marca-texto por baixo da caneta.
  for (const s of items) if (s.k !== "p") Ink.draw(l.base, s);
  for (const s of items) if (s.k === "p") Ink.draw(l.base, s);
  const open = document.activeElement;
  if (l.el.contains(open) && open.tagName === "TEXTAREA") return;
  l.el.querySelectorAll("textarea").forEach((t) => t.remove());
  items.filter((s) => s.k === "n").forEach((s) => noteBox(l, s));
}

function noteBox(l, s) {
  const t = document.createElement("textarea");
  t.className = "note";
  t.value = s.t;
  t.rows = 1;
  t.placeholder = "Escreva…";
  t.setAttribute("aria-label", "Nota");
  t.style.left = `${s.x * l.u}px`;
  t.style.top = `${s.y * l.u}px`;
  t.style.fontSize = `${Math.max(9, 12 * l.u)}px`;
  for (const ev of ["pointerdown", "pointermove", "pointerup"]) t.addEventListener(ev, (e) => { if (dock.k !== "e") e.stopPropagation(); });
  t.addEventListener("pointerdown", (e) => { if (dock.k === "e") { e.stopPropagation(); e.preventDefault(); notes.change([], [s]); } });
  t.addEventListener("blur", () => {
    const v = t.value.trim();
    t.remove();
    if (v === s.t) { if (v) noteBox(l, s); return; }
    if (!v) notes.change([], [s]);
    else notes.change([{ ...s, t: v }], notes.items.includes(s) ? [s] : []);
  });
  t.addEventListener("keydown", (e) => { e.stopPropagation(); if (e.key === "Escape") t.blur(); });
  l.el.append(t);
  return t;
}
const addNote = (g, x, y) => setTimeout(() => noteBox(layers.get(g), { k: "n", g, x: Math.round(x), y: Math.round(y), t: "" }).focus());

// ---------- Folha de rascunho ----------
const pad = {};
function sizePad() {
  if ($("pad").hidden) return;
  const r = $("pad-base").getBoundingClientRect();
  pad.base = context($("pad-base"), r.width, r.height, 1);
  pad.live = context($("pad-live"), r.width, r.height, 1);
  pad.left = r.left;
  paintPad();
}
function paintPad(except = []) {
  if (!pad.base) return;
  const items = notes.of("r").filter((s) => !except.includes(s)), y = $("pad-scroll").scrollTop;
  let end = 0;
  wipe(pad.base);
  pad.base.save();
  pad.base.translate(0, -y);
  for (const s of items) { Ink.draw(pad.base, s); for (let i = 1; i < s.p.length; i += 3) end = Math.max(end, s.p[i]); }
  pad.base.restore();
  $("pad-size").style.height = `${end + $("pad-scroll").clientHeight * 1.5}px`; // sempre sobra papel
}
$("pad-scroll").addEventListener("scroll", () => requestAnimationFrame(() => paintPad()), { passive: true });
{
  const p = pen({ get live() { return pad.live; } }, "r", (e) => [e.clientX - pad.left, e.clientY - 46 + $("pad-scroll").scrollTop, 1], (dx, dy) => $("pad-scroll").scrollBy(0, dy));
  // No rascunho a caneta sempre escreve, mesmo com a "mão" escolhida.
  p.tool = () => { const t = dock.tool(); return "vn".includes(t.k) ? { ...t, k: "p" } : t; };
  p.live = (s, from) => { if (from <= 1) wipe(pad.live); pad.live.save(); pad.live.translate(0, -$("pad-scroll").scrollTop); Ink.draw(pad.live, s, from || 1, true); pad.live.restore(); };
  p.end = (s) => { wipe(pad.live); notes.change([s]); };
  Ink.bind($("pad-scroll"), p);
}
$("b-pad").onclick = () => {
  const on = $("pad").hidden;
  $("pad").hidden = !on;
  body.classList.toggle("pad", on);
  $("b-pad").classList.toggle("on", on);
  sizePad();
};

// ---------- Ferramentas ----------
const host = $("dock").attachShadow({ mode: "open" });
$("dock").style.cssText = "position:absolute;inset:auto 0 0;height:0;z-index:7";
const picked = (k) => {
  body.classList.toggle("draw", k !== "v");
  body.classList.toggle("erase", k === "e");
  body.classList.toggle("notes", k === "n");
  if (k !== "v") hidePop();
};
const dock = Ink.dock(host, {
  tools: ["v", "p", "h", "e", "l", "n"], picked, undo: () => notes.undo(), redo: () => notes.redo(), clear: () => notes.change([], [...notes.items]),
  memory: { get: () => store("caneta"), set: (v) => store("caneta", v) },
});
function dock_tool() { return dock.tool(); }
/** Botão de lápis do Orla: liga e desliga a caneta. */
globalThis.__orlaPdf = {
  ink: () => dock.pick(dock.k === "v" ? "p" : "v"), print: () => print(), save: () => $("b-save").click(),
  zoom: (d) => (d > 0 ? view.increaseScale() : d < 0 ? view.decreaseScale() : $("z-fit").onclick()),
};

// Selecionar texto mostra: grifar, copiar e ouvir.
const hidePop = () => { $("pop").hidden = true; };
document.addEventListener("pointerdown", (e) => { if (!$("pop").contains(e.target)) hidePop(); }, true);
$("viewer").addEventListener("pointerup", () => setTimeout(() => {
  const sel = getSelection();
  if (dock.k !== "v" || sel.isCollapsed || !sel.toString().trim()) return;
  const r = sel.getRangeAt(0).getBoundingClientRect(), pop = $("pop");
  pop.replaceChildren(...Ink.COLORS.h.map((c) => {
    const b = document.createElement("button");
    b.className = "c";
    b.style.setProperty("--c", c);
    b.title = "Grifar";
    b.onclick = () => { mark(sel, c); hidePop(); };
    return b;
  }), ...[["Copiar", () => navigator.clipboard.writeText(sel.toString())], ["Ouvir", () => { speechSynthesis.cancel(); const s = new SpeechSynthesisUtterance(sel.toString()); s.lang = "pt-BR"; speechSynthesis.speak(s); }]].map(([l, f]) => {
    const b = document.createElement("button");
    b.textContent = l;
    b.onclick = () => { f(); hidePop(); };
    return b;
  }));
  pop.hidden = false;
  pop.style.left = `${Math.max(8, Math.min(innerWidth - pop.offsetWidth - 8, r.left + r.width / 2 - pop.offsetWidth / 2))}px`;
  pop.style.top = `${r.top > 100 ? r.top - 46 : r.bottom + 8}px`;
}, 10));
function mark(sel, c) {
  const rects = [...sel.getRangeAt(0).getClientRects()], out = [];
  for (const [g, l] of layers) {
    const b = l.el.getBoundingClientRect(), rows = [];
    for (const r of rects) {
      const cy = r.top + r.height / 2;
      if (r.width < 2 || r.height > b.height / 3 || cy < b.top || cy > b.bottom || r.left < b.left - 2 || r.right > b.right + 2) continue;
      // Junta os pedaços da mesma linha para a cor não dobrar.
      const row = rows.find((q) => Math.abs(q.y + q.h / 2 - cy) < Math.min(q.h, r.height) / 2);
      if (row) { const x2 = Math.max(row.x + row.w, r.right), y2 = Math.max(row.y + row.h, r.bottom); row.x = Math.min(row.x, r.left); row.y = Math.min(row.y, r.top); row.w = x2 - row.x; row.h = y2 - row.y; }
      else rows.push({ x: r.left, y: r.top, w: r.width, h: r.height });
    }
    if (rows.length) out.push({ k: "t", g, c, r: rows.map((q) => [(q.x - b.left) / l.u, (q.y - b.top) / l.u, q.w / l.u, q.h / l.u].map((v) => Math.round(v * 10) / 10)) });
  }
  sel.removeAllRanges();
  notes.change(out);
}

// ---------- Navegar ----------
bus.on("pagesinit", () => {
  view.currentScaleValue = "page-width";
  if (view.currentScale > 1.6) view.currentScale = 1.6;
  if (meta.notes?.page > 1) view.currentPageNumber = Math.min(meta.notes.page, pdf.numPages);
});
bus.on("pagerendered", ({ source, cssTransform }) => { if (source?.div) layer(source, cssTransform); });
bus.on("pagechanging", ({ pageNumber }) => { $("page").value = pageNumber; mine(pageNumber); save(); });
bus.on("scalechanging", ({ scale }) => { $("z-fit").textContent = `${Math.round(scale * 100)}%`; hidePop(); });
bus.on("updatefindmatchescount", ({ matchesCount: m }) => { $("hits").textContent = m.total ? `${m.current}/${m.total}` : ""; });
bus.on("updatefindcontrolstate", ({ state, matchesCount: m }) => { $("hits").textContent = state === 1 ? "nada" : m?.total ? `${m.current}/${m.total}` : ""; });
$("page").onchange = () => { const n = parseInt($("page").value, 10); if (n >= 1 && n <= pdf.numPages) view.currentPageNumber = n; else $("page").value = view.currentPageNumber; };
$("z-in").onclick = () => view.increaseScale();
$("z-out").onclick = () => view.decreaseScale();
$("z-fit").onclick = () => { view.currentScaleValue = "page-width"; };
$("b-two").onclick = () => { view.spreadMode = view.spreadMode ? 0 : 1; $("b-two").classList.toggle("on", !!view.spreadMode); view.currentScaleValue = "page-width"; };
const night = (on) => { root.classList.toggle("night", on); $("b-night").classList.toggle("on", on); store("noturno", on); };
$("b-night").onclick = () => night(!root.classList.contains("night"));
night(!!store("noturno"));
const search = (type, back = false) => bus.dispatch("find", { source: window, type, query: $("q").value, caseSensitive: false, entireWord: false, highlightAll: true, findPrevious: back, matchDiacritics: false });
$("q").oninput = () => search("");
$("find").onsubmit = (e) => { e.preventDefault(); search("again"); };
$("q").onkeydown = (e) => { if (e.key === "Enter" && e.shiftKey) { e.preventDefault(); search("again", true); } if (e.key === "Escape") { $("q").value = ""; search(""); $("box").focus(); } };
new ResizeObserver(() => { const v = view.currentScaleValue; if (["page-width", "auto"].includes(v)) view.currentScaleValue = v; sizePad(); }).observe($("main"));

// ---------- Páginas e sumário ----------
let thumbs = null;
const mine = (n) => { thumbs?.forEach((b, i) => b.classList.toggle("on", i === n - 1)); if (!$("side").hidden) thumbs?.[n - 1].scrollIntoView({ block: "nearest" }); };
async function fillSide() {
  if (thumbs) return;
  const first = (await pdf.getPage(1)).getViewport({ scale: 1 });
  const seen = new IntersectionObserver((all) => all.filter((x) => x.isIntersecting).forEach(async ({ target }) => {
    seen.unobserve(target);
    const p = await pdf.getPage(+target.dataset.n), v0 = p.getViewport({ scale: 1 }), v = p.getViewport({ scale: 186 / v0.width });
    const c = document.createElement("canvas");
    c.width = v.width;
    c.height = v.height;
    await p.render({ canvas: c, viewport: v }).promise;
    target.firstChild.replaceWith(c);
  }), { root: $("thumbs"), rootMargin: "200px" });
  thumbs = Array.from({ length: pdf.numPages }, (_, i) => {
    const b = document.createElement("button"), d = document.createElement("div");
    b.dataset.n = i + 1;
    d.style.height = `${(124 * first.height) / first.width}px`;
    b.append(d, String(i + 1));
    b.onclick = () => { view.currentPageNumber = i + 1; };
    seen.observe(b);
    return b;
  });
  $("thumbs").append(...thumbs);
  const toc = $("toc"), add = (items, depth) => items?.forEach((it) => {
    const b = document.createElement("button");
    b.textContent = it.title;
    b.style.paddingLeft = `${8 + depth * 12}px`;
    b.onclick = () => links.goToDestination(it.dest);
    toc.append(b);
    if (depth < 4) add(it.items, depth + 1);
  });
  add(await pdf.getOutline(), 0);
  if (!toc.childNodes.length) toc.textContent = "Este PDF não tem sumário.";
  mine(view.currentPageNumber);
}
$("b-side").onclick = () => { const on = $("side").hidden; $("side").hidden = !on; body.classList.toggle("side", on); $("b-side").classList.toggle("on", on); if (on) fillSide(); };
const tab = (t) => { $("s-thumbs").classList.toggle("on", !t); $("s-toc").classList.toggle("on", t); $("thumbs").hidden = t; $("toc").hidden = !t; };
$("s-thumbs").onclick = () => tab(false);
$("s-toc").onclick = () => tab(true);

// ---------- Baixar e imprimir ----------
async function annotated() {
  const { PDFDocument, rgb, LineCapStyle, BlendMode, StandardFonts } = await import("./lib/pdf-lib.mjs");
  const out = await PDFDocument.load(await pdf.getData());
  const color = (c) => rgb(...[1, 3, 5].map((i) => parseInt(c.slice(i, i + 2), 16) / 255));
  const font = await out.embedFont(StandardFonts.Helvetica);
  const known = new Set(font.getCharacterSet());
  for (const g of new Set(notes.items.map((s) => s.g))) {
    if (g === "r") continue;
    const page = out.getPage(g - 1), vp = (await pdf.getPage(g)).getViewport({ scale: 1 });
    const to = (x, y) => vp.convertToPdfPoint(x, y);
    // drawSvgPath usa y para baixo a partir da origem.
    const xy = (x, y) => { const [a, b] = to(x, y); return `${a.toFixed(2)} ${(-b).toFixed(2)}`; };
    const line = (d, s, w, soft) => page.drawSvgPath(d, { x: 0, y: 0, borderColor: color(s.c), borderWidth: w, borderLineCap: LineCapStyle.Round, ...(soft ? { borderOpacity: 0.38, blendMode: BlendMode.Multiply } : {}) });
    const items = notes.of(g);
    for (const s of [...items.filter((s) => s.k !== "p"), ...items.filter((s) => s.k === "p")]) {
      const p = s.p;
      if (s.k === "t") {
        for (const [x, y, w, h] of s.r) page.drawSvgPath(`M ${xy(x, y)} L ${xy(x + w, y)} L ${xy(x + w, y + h)} L ${xy(x, y + h)} Z`, { x: 0, y: 0, color: color(s.c), opacity: 0.38, blendMode: BlendMode.Multiply });
      } else if (s.k === "n") {
        const lines = s.t.split("\n").map((l) => [...l].map((c) => (known.has(c.codePointAt(0)) ? c : "?")).join(""));
        const w = Math.max(...lines.map((l) => font.widthOfTextAtSize(l, 10))) + 10, h = lines.length * 13 + 7;
        page.drawSvgPath(`M ${xy(s.x, s.y)} L ${xy(s.x + w, s.y)} L ${xy(s.x + w, s.y + h)} L ${xy(s.x, s.y + h)} Z`, { x: 0, y: 0, color: rgb(1, 0.96, 0.67) });
        const { degrees } = await import("./lib/pdf-lib.mjs");
        lines.forEach((l, i) => { const [x, y] = to(s.x + 5, s.y + 13 + i * 13); page.drawText(l, { x, y, size: 10, font, rotate: degrees(vp.rotation) }); });
      } else if (s.k === "h" || p.length === 3) {
        let d = `M ${xy(p[0], p[1])}`;
        for (let i = 3; i < p.length; i += 3) d += ` L ${xy(p[i], p[i + 1])}`;
        if (p.length === 3) d += ` L ${xy(p[0] + 0.01, p[1])}`;
        line(d, s, s.k === "h" ? s.w : Ink.thick(s, p[2]), s.k === "h");
      } else {
        // Junta trechos com quase a mesma pressão num caminho só.
        for (let i = 3; i < p.length;) {
          const w = Math.round(Ink.thick(s, (p[i - 1] + p[i + 2]) / 2) * 5) / 5;
          let d = `M ${xy(p[i - 3], p[i - 2])}`;
          do { d += ` L ${xy(p[i], p[i + 1])}`; i += 3; } while (i < p.length && Math.round(Ink.thick(s, (p[i - 1] + p[i + 2]) / 2) * 5) / 5 === w);
          line(d, s, Math.max(0.2, w));
        }
      }
    }
  }
  const scratch = notes.of("r");
  if (scratch.length) {
    // O rascunho vai no fim, em folhas A4.
    const wide = Math.max(560, ...scratch.flatMap((s) => s.p.filter((_, i) => i % 3 === 0))) + 20, k = 595 / wide, tall = 842 / k;
    const sheets = [];
    for (const s of scratch) {
      const n = Math.floor(Math.min(...s.p.filter((_, i) => i % 3 === 1)) / tall);
      while (sheets.length <= n) sheets.push(out.addPage([595, 842]));
      let d = "";
      for (let i = 0; i < s.p.length; i += 3) d += `${i ? "L" : "M"} ${(s.p[i] * k).toFixed(2)} ${((s.p[i + 1] - n * tall) * k).toFixed(2)} `;
      if (s.p.length === 3) d += `L ${(s.p[0] * k + 0.01).toFixed(2)} ${((s.p[1] - n * tall) * k).toFixed(2)}`;
      sheets[n].drawSvgPath(d, { x: 0, y: 842, borderColor: color(s.c), borderWidth: s.w * k, borderLineCap: LineCapStyle.Round, borderOpacity: s.k === "h" ? 0.38 : 1 });
    }
  }
  return out.save();
}
const busy = async (b, f) => { b.disabled = true; try { await f(); } catch (e) { say(/encrypt/i.test(e.message) ? "Este PDF é protegido e não deixa salvar uma cópia." : `Não deu certo: ${e.message}`, 5000); } b.disabled = false; };
$("b-save").onclick = () => busy($("b-save"), async () => {
  say("Preparando o PDF…", 0);
  document.activeElement?.blur();
  const name = await (await api("export", "", { method: "POST", body: await annotated() })).text();
  say(`Salvo em Downloads: ${name}`, 5000);
});
const print = () => busy($("b-print"), async () => {
  const box = $("print");
  for (let n = 1; n <= pdf.numPages; n++) {
    say(`Preparando página ${n} de ${pdf.numPages}…`, 0);
    const p = await pdf.getPage(n), v = p.getViewport({ scale: 3 }), c = document.createElement("canvas");
    c.width = v.width;
    c.height = v.height;
    await p.render({ canvas: c, viewport: v, intent: "print" }).promise;
    const x = c.getContext("2d");
    x.setTransform(3, 0, 0, 3, 0, 0);
    notes.of(n).forEach((s) => Ink.draw(x, s));
    const img = new Image();
    img.src = URL.createObjectURL(await new Promise((r) => c.toBlob(r, "image/jpeg", 0.93)));
    await img.decode();
    box.append(img);
    c.width = 0;
  }
  $("msg").classList.remove("on");
  globalThis.print();
  box.querySelectorAll("img").forEach((i) => URL.revokeObjectURL(i.src));
  box.replaceChildren();
});
$("b-print").onclick = print;

// ---------- Teclado ----------
addEventListener("keydown", (e) => {
  const typing = /INPUT|TEXTAREA/.test(document.activeElement?.tagName);
  const k = e.key.toLowerCase();
  if (e.ctrlKey && !e.altKey) {
    const run = { z: () => (e.shiftKey ? notes.redo() : notes.undo()), y: () => notes.redo(), f: () => { $("q").focus(); $("q").select(); }, "+": () => view.increaseScale(), "=": () => view.increaseScale(), "-": () => view.decreaseScale(), 0: () => $("z-fit").onclick() }[k];
    if (run && !(typing && "zy".includes(k))) { e.preventDefault(); run(); }
    return;
  }
  if (typing || e.altKey || e.metaKey) return;
  if (k === "escape") dock.pick("v");
  const t = { v: "v", p: "p", m: "h", b: "e", l: "l", n: "n" }[k];
  if (t) dock.pick(t);
});
$("box").addEventListener("wheel", (e) => { if (e.ctrlKey) { e.preventDefault(); e.deltaY < 0 ? view.increaseScale() : view.decreaseScale(); } }, { passive: false });

view.setDocument(pdf);
links.setDocument(pdf);
$("pages").textContent = `de ${pdf.numPages}`;
$("box").focus();
