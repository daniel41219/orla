// Pincel por cima de qualquer site. O Orla injeta este arquivo (junto com ink.js) quando a pessoa pede.
// Os traços ficam presos ao conteúdo: rolar a página, ou uma caixa dentro dela, leva o desenho junto.
function orlaPage(opts) {
  if (window.top !== window || globalThis.__orlaInk) return;
  const host = document.createElement("div");
  host.style.cssText = "all:initial;position:fixed;inset:0;z-index:2147483647;pointer-events:none;";
  const root = host.attachShadow({ mode: "closed" });
  const sheet = new CSSStyleSheet();
  sheet.replaceSync(`
    .surf, canvas { position: fixed; inset: 0; } canvas { width: 100%; height: 100%; pointer-events: none; }
    .surf { pointer-events: none; } .surf.on { pointer-events: auto; cursor: crosshair; } .surf.erase { cursor: cell; }
    .board { position: fixed; inset: 0 0 0 auto; width: 44%; box-sizing: border-box; overflow-y: scroll; pointer-events: auto; border-left: 1px solid rgba(0,0,0,.15); box-shadow: -8px 0 30px rgba(0,0,0,.14); background: #fff radial-gradient(circle, #d3d3da 1px, transparent 1.2px) 0 0/22px 22px local; }
    .fab { all: unset; position: fixed; right: 18px; bottom: 18px; width: 44px; height: 44px; border-radius: 22px; display: grid; place-items: center; pointer-events: auto; cursor: default; background: rgba(250,250,252,.94); color: #1d1d1f; box-shadow: 0 0 0 .5px rgba(0,0,0,.14), 0 6px 22px rgba(0,0,0,.22); }
    .fab { transition: transform .3s cubic-bezier(.3, 1.7, .5, 1); } .fab:active { transform: scale(.88); transition-duration: .06s; }
    .fab svg { width: 22px; height: 22px; fill: none; stroke: currentColor; stroke-width: 1.6; stroke-linecap: round; stroke-linejoin: round; }
    [hidden] { display: none !important; }`);
  root.adoptedStyleSheets = [sheet];
  const make = (tag, cls) => { const e = document.createElement(tag); if (cls) e.className = cls; root.append(e); return e; };
  const board = make("div", "board"), paper = document.createElement("div");
  board.hidden = true;
  board.append(paper);
  const baseC = make("canvas"), liveC = make("canvas"), surf = make("div", "surf");
  let base, live, dirty = false, want = null, frame = 0, bar = null;

  // ---------- Onde o traço fica preso ----------
  const main = () => document.scrollingElement || document.documentElement;
  const boxes = new Map();
  const pathOf = (el) => {
    const out = [];
    for (; el && el !== document.body && el !== document.documentElement; el = el.parentElement) {
      if (el.id) { out.unshift(`#${CSS.escape(el.id)}`); break; }
      out.unshift(`${el.localName}:nth-child(${[...el.parentElement.children].indexOf(el) + 1})`);
    }
    return out.join(">");
  };
  const boxOf = (g) => {
    if (g === "") return main();
    if (g === "r") return board;
    let el = boxes.get(g);
    if (!el?.isConnected) {
      try { el = document.querySelector(g); } catch { el = null; }
      boxes.set(g, el);
    }
    return el;
  };
  const scrolls = (el) => el.scrollHeight > el.clientHeight + 4 && /auto|scroll|overlay/.test(getComputedStyle(el).overflowY);
  const inBoard = (x) => !board.hidden && x >= board.getBoundingClientRect().left;
  function groupAt(x, y) {
    if (inBoard(x)) return "r";
    for (let el = document.elementsFromPoint(x, y).find((e) => e !== host); el && el !== document.body && el !== document.documentElement; el = el.parentElement) {
      if (scrolls(el)) { const g = pathOf(el); boxes.set(g, el); return g; }
    }
    return "";
  }
  /** Distância entre a tela e o conteúdo da caixa. */
  const offset = (g) => {
    const el = boxOf(g);
    if (!el) return null;
    if (g === "") return [scrollX, scrollY];
    const r = el.getBoundingClientRect();
    return r.width ? [el.scrollLeft - r.left, el.scrollTop - r.top, r] : null;
  };

  // ---------- Desenho ----------
  function size() {
    const dpr = devicePixelRatio;
    [base, live] = [baseC, liveC].map((c) => {
      c.width = Math.round(innerWidth * dpr);
      c.height = Math.round(innerHeight * dpr);
      const x = c.getContext("2d");
      x.scale(dpr, dpr);
      return x;
    });
    paint();
  }
  const wipe = (x) => x.clearRect(0, 0, innerWidth, innerHeight);
  function within(ctx, g, f) {
    const o = offset(g);
    if (!o || (g === "r" && board.hidden)) return;
    ctx.save();
    ctx.beginPath();
    if (o[2]) ctx.rect(o[2].left, o[2].top, o[2].width, o[2].height);
    else ctx.rect(0, 0, innerWidth, innerHeight);
    ctx.clip();
    if (g !== "r" && !board.hidden) { ctx.beginPath(); ctx.rect(0, 0, board.getBoundingClientRect().left, innerHeight); ctx.clip(); }
    ctx.translate(-o[0], -o[1]);
    f(o);
    ctx.restore();
  }
  const reach = new WeakMap(); // traço -> [topo, base]
  const span = (s) => {
    let r = reach.get(s);
    if (!r) {
      let a = Infinity, b = -Infinity;
      for (let i = 1; i < s.p.length; i += 3) { a = Math.min(a, s.p[i]); b = Math.max(b, s.p[i]); }
      reach.set(s, (r = [a - s.w * 2, b + s.w * 2]));
    }
    return r;
  };
  let gone = [];
  function paint() {
    frame = 0;
    wipe(base);
    const groups = Map.groupBy(notes.items.filter((s) => !gone.includes(s)), (s) => s.g);
    for (const [g, items] of groups) within(base, g, ([, y]) => {
      const seen = items.filter((s) => { const [a, b] = span(s); return b > y && a < y + innerHeight; });
      for (const s of seen) if (s.k === "h") Ink.draw(base, s);
      for (const s of seen) if (s.k !== "h") Ink.draw(base, s);
    });
    if (!board.hidden) paper.style.height = `${Math.max(0, ...notes.of("r").map((s) => span(s)[1])) + board.clientHeight * 1.5}px`;
  }
  const soon = () => { frame ||= requestAnimationFrame(paint); };
  const notes = new Ink.Notes([], () => { dirty = true; paint(); });

  // ---------- Caneta ----------
  let group = "";
  const boxAt = (e) => boxOf(groupAt(e.clientX, e.clientY)) ?? main();
  Ink.bind(surf, {
    tool: () => bar.tool(),
    start(e) { group = groupAt(e.clientX, e.clientY); return true; },
    group: () => group,
    point(e) { const o = offset(group) ?? [0, 0]; return [e.clientX + o[0], e.clientY + o[1], 1]; },
    live(s, from) { if (from <= 1) wipe(live); within(live, group, () => Ink.draw(live, s, from || 1, true)); },
    end(s) { wipe(live); notes.change([s]); },
    erase(x, y) { const hit = notes.of(group).filter((s) => !gone.includes(s) && Ink.near(s, x, y, 7)); if (hit.length) { gone.push(...hit); paint(); } },
    eraseEnd() { const d = gone; gone = []; notes.change([], d); },
    pan: (dx, dy) => boxOf(group || "")?.scrollBy(dx, dy),
  });
  // A folha invisível recebe a roda do mouse: repassa para o que está embaixo.
  surf.addEventListener("wheel", (e) => {
    if (e.ctrlKey) return;
    e.preventDefault();
    const k = e.deltaMode === 1 ? 32 : 1;
    boxAt(e).scrollBy({ left: e.deltaX * k, top: e.deltaY * k, behavior: "instant" });
  }, { passive: false });
  surf.addEventListener("pointerdown", (e) => { if (e.pointerType === "touch") group = groupAt(e.clientX, e.clientY); }, true);
  addEventListener("scroll", soon, { capture: true, passive: true });
  board.addEventListener("scroll", soon, { passive: true });
  addEventListener("resize", size);

  // ---------- Barra ----------
  let on = false;
  const picked = (k) => { surf.classList.toggle("on", on && k !== "v"); surf.classList.toggle("erase", k === "e"); };
  bar = Ink.dock(root, {
    tools: ["v", "p", "h", "e", "l"], picked, undo: () => notes.undo(), redo: () => notes.redo(), clear: () => notes.change([], [...notes.items]),
    extra: [
      ["Folha de rascunho", "board", (b) => { board.hidden = !board.hidden; b.classList.toggle("on", !board.hidden); paint(); }],
      ["Fechar a caneta (os desenhos ficam)", "x", () => toggle(false)],
    ],
    memory: { get: () => opts.pen, set: (v) => { opts.pen = v; penChanged = true; } },
  });
  let penChanged = false;
  bar.el.hidden = true;
  let fab = null;
  if (opts.button) {
    fab = make("button", "fab");
    fab.title = "Escrever na página (Ctrl+Shift+E)";
    fab.setAttribute("aria-label", "Escrever na página");
    const NS = "http://www.w3.org/2000/svg", s = document.createElementNS(NS, "svg"), p = document.createElementNS(NS, "path");
    s.setAttribute("viewBox", "0 0 24 24");
    p.setAttribute("d", Ink.ICON.p);
    s.append(p);
    fab.append(s);
    fab.addEventListener("click", () => toggle(true));
  }
  function toggle(v = !on) {
    on = v;
    bar.el.hidden = !on;
    if (fab) fab.hidden = on;
    if (!on && !board.hidden) { board.hidden = true; bar.more[0].classList.remove("on"); }
    bar.pick(on ? "p" : "v");
    paint();
    return on;
  }
  addEventListener("keydown", (e) => {
    if (!on || bar.k === "v") return;
    const k = e.key.toLowerCase();
    const run = k === "escape" ? () => bar.pick("v") : e.ctrlKey && !e.altKey ? { z: () => (e.shiftKey ? notes.redo() : notes.undo()), y: () => notes.redo() }[k] : null;
    if (run) { e.preventDefault(); e.stopImmediatePropagation(); run(); }
  }, true);

  // ---------- Guardar ----------
  // Sites de uma página só trocam de questão sem recarregar: cada endereço tem o seu desenho.
  const where = () => location.origin + location.pathname + location.search + (/^#[/!]/.test(location.hash) ? location.hash : "");
  let here = where(), left = [];
  function check() {
    if (!host.isConnected) document.documentElement.append(host);
    if (where() === here) return;
    if (dirty) left.push({ u: here, items: notes.items });
    here = want = where();
    dirty = false;
    boxes.clear();
    Object.assign(notes, { items: [], done: [], undone: [] });
    paint();
  }
  globalThis.__orlaInk = {
    toggle,
    /** O Orla chama de tempos em tempos para guardar o que mudou. */
    take() {
      check();
      const save = left;
      left = [];
      if (dirty) save.push({ u: here, items: notes.items });
      dirty = false;
      const r = { on, save, want, pen: penChanged ? opts.pen : null };
      want = null;
      penChanged = false;
      return r;
    },
    load(u, items) { if (u === here && !notes.items.length) { notes.items = items; paint(); } },
  };
  setInterval(check, 500);
  document.documentElement.append(host);
  notes.items = opts.items ?? [];
  size();
  // Conteúdo que carrega depois muda de lugar: redesenha.
  new ResizeObserver(soon).observe(document.documentElement);
}
