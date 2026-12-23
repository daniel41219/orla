// Caneta do Orla. O mesmo código desenha nos PDFs e por cima dos sites.
// Um traço é { k, g, c, w, p }: tipo, grupo (página ou área), cor, espessura e pontos [x, y, pressão, …].
// Tipos: p caneta, h marca-texto, t texto grifado (r = retângulos), n nota (x, y, t).
const Ink = (() => {
  const SVG = "http://www.w3.org/2000/svg";
  const thick = (s, p) => s.w * (0.3 + 1.4 * p); // pressão 0,5 (mouse) = espessura escolhida

  function segment(ctx, s, i) {
    const p = s.p, a = (i - 1) * 3, b = i * 3;
    const mx = (p[a] + p[b]) / 2, my = (p[a + 1] + p[b + 1]) / 2;
    ctx.beginPath();
    if (i === 1) ctx.moveTo(p[0], p[1]);
    else ctx.moveTo((p[a - 3] + p[a]) / 2, (p[a - 2] + p[a + 1]) / 2);
    ctx.quadraticCurveTo(p[a], p[a + 1], mx, my);
    ctx.lineWidth = thick(s, (p[a + 2] + p[b + 2]) / 2);
    ctx.stroke();
  }

  /** Desenha um item. `from` continua um traço em andamento sem refazer o começo. */
  function draw(ctx, s, from = 1, live = false) {
    ctx.save();
    ctx.lineCap = ctx.lineJoin = "round";
    ctx.strokeStyle = ctx.fillStyle = s.c;
    const p = s.p, n = p ? p.length / 3 : 0;
    if (s.k === "t") {
      ctx.globalAlpha = 0.38;
      for (const [x, y, w, h] of s.r) ctx.fillRect(x, y, w, h);
    } else if (s.k === "h") {
      ctx.globalAlpha = 0.38;
      ctx.lineWidth = s.w;
      ctx.beginPath();
      ctx.moveTo(p[0], p[1]);
      if (n === 1) ctx.lineTo(p[0] + 0.01, p[1]);
      for (let i = 1; i < n - 1; i++) ctx.quadraticCurveTo(p[i * 3], p[i * 3 + 1], (p[i * 3] + p[i * 3 + 3]) / 2, (p[i * 3 + 1] + p[i * 3 + 4]) / 2);
      if (n > 1) ctx.lineTo(p[n * 3 - 3], p[n * 3 - 2]);
      ctx.stroke();
    } else if (s.k === "p") {
      if (n === 1) {
        ctx.beginPath();
        ctx.arc(p[0], p[1], thick(s, p[2]) / 2, 0, 7);
        ctx.fill();
      } else {
        for (let i = Math.max(1, from); i < n; i++) segment(ctx, s, i);
        const e = (n - 1) * 3;
        // Em andamento, o fim ainda vai virar curva: desenhar agora engrossaria o traço.
        if (live) return ctx.restore();
        ctx.beginPath();
        ctx.moveTo((p[e - 3] + p[e]) / 2, (p[e - 2] + p[e + 1]) / 2);
        ctx.lineTo(p[e], p[e + 1]);
        ctx.lineWidth = thick(s, p[e + 2]);
        ctx.stroke();
      }
    }
    ctx.restore();
  }

  function near(s, x, y, r) {
    if (s.k === "t") return s.r.some(([a, b, w, h]) => x > a - r && x < a + w + r && y > b - r && y < b + h + r);
    if (!s.p) return false;
    const d = r + s.w / 2, p = s.p;
    if (p.length === 3) return Math.hypot(x - p[0], y - p[1]) < d;
    for (let i = 3; i < p.length; i += 3) {
      const ax = p[i - 3], ay = p[i - 2], dx = p[i] - ax, dy = p[i + 1] - ay, len = dx * dx + dy * dy;
      const t = len ? Math.max(0, Math.min(1, ((x - ax) * dx + (y - ay) * dy) / len)) : 0;
      if (Math.hypot(x - ax - t * dx, y - ay - t * dy) < d) return true;
    }
    return false;
  }

  /** Lista de anotações com desfazer e refazer. */
  class Notes {
    constructor(items, changed) { this.items = items; this.changed = changed; this.done = []; this.undone = []; }
    swap(add, del) {
      const gone = new Set(del);
      this.items = this.items.filter((s) => !gone.has(s)).concat(add);
      this.changed([...add, ...del]);
    }
    change(add, del = []) { if (!add.length && !del.length) return; this.swap(add, del); this.done.push([add, del]); this.undone = []; }
    undo() { const c = this.done.pop(); if (c) { this.swap(c[1], c[0]); this.undone.push(c); } }
    redo() { const c = this.undone.pop(); if (c) { this.swap(c[0], c[1]); this.done.push(c); } }
    of(g) { return this.items.filter((s) => s.g === g); }
  }

  const round = (n) => Math.round(n * 100) / 100;

  /**
   * Liga caneta, mouse e toque a um elemento.
   * o: { tool(), point(e) -> [x, y, escala], start?(e), live(s, from), end(s), erase(x, y, escala), eraseEnd(), pan(dx, dy) }
   */
  function bind(el, o) {
    let cur = null, erasing = false, id = null, touch = null, penAt = 0;
    const add = (e, first) => {
      let [x, y, scale] = o.point(e);
      const p = cur.p, n = p.length;
      // Caneta sem pressão (ou mouse) usa um valor médio.
      let force = e.pointerType === "pen" && e.pressure > 0 ? Math.pow(e.pressure, 0.75) : 0.5;
      if (cur.straight || e.shiftKey) {
        if (!first) { cur.p = [p[0], p[1], 0.5, round(x), round(y), 0.5]; cur.again = true; }
        else p.push(round(x), round(y), 0.5);
        return;
      }
      if (!first) {
        // Suaviza o tremor da mão sem deixar o traço para trás.
        x = p[n - 3] + (x - p[n - 3]) * 0.7;
        y = p[n - 2] + (y - p[n - 2]) * 0.7;
        force = p[n - 1] + (force - p[n - 1]) * 0.5;
        if (Math.hypot(x - p[n - 3], y - p[n - 2]) * scale < 0.6) return;
      }
      p.push(round(x), round(y), round(force));
    };
    const down = (e) => {
      if (id !== null || e.button === 1) return;
      if (e.pointerType === "touch") {
        // Dedo e palma só rolam a página; quem escreve é a caneta ou o mouse.
        if (e.isPrimary && Date.now() - penAt > 400) touch = [e.pointerId, e.clientX, e.clientY];
        e.preventDefault();
        return;
      }
      e.preventDefault();
      e.stopPropagation();
      if (e.pointerType === "pen") penAt = Date.now();
      const t = o.tool();
      id = e.pointerId;
      try { el.setPointerCapture(id); } catch {}
      if (o.start?.(e, t) === false) { id = null; return; }
      // Botão da caneta ou a borracha na outra ponta apagam em qualquer ferramenta.
      erasing = t.k === "e" || (e.buttons & 34) !== 0;
      if (erasing) return o.erase(...o.point(e));
      cur = { k: t.k === "l" ? "p" : t.k, g: o.group?.(e) ?? 0, c: t.c, w: t.w, p: [] };
      if (t.k === "l") Object.defineProperty(cur, "straight", { value: true });
      Object.defineProperty(cur, "again", { value: false, writable: true });
      add(e, true);
      o.live(cur, 1);
    };
    const move = (e) => {
      if (touch && e.pointerId === touch[0]) { o.pan(touch[1] - e.clientX, touch[2] - e.clientY); touch[1] = e.clientX; touch[2] = e.clientY; return; }
      if (e.pointerId !== id) return;
      e.preventDefault();
      e.stopPropagation();
      if (e.pointerType === "pen") penAt = Date.now();
      const all = e.getCoalescedEvents?.();
      const evs = all?.length ? all : [e];
      if (erasing) { for (const c of evs) o.erase(...o.point(c)); return; }
      const from = cur.p.length / 3;
      for (const c of evs) add(c, false);
      if (cur.p.length / 3 !== from || cur.again) o.live(cur, cur.again || cur.k === "h" ? 0 : from);
    };
    const up = (e) => {
      if (touch && e.pointerId === touch[0]) touch = null;
      if (e.pointerId !== id) return;
      id = null;
      if (erasing) { erasing = false; o.eraseEnd(); return; }
      const s = cur;
      cur = null;
      if (s) o.end({ ...s });
    };
    el.style.touchAction = "none";
    el.addEventListener("pointerdown", down);
    el.addEventListener("pointermove", move);
    el.addEventListener("pointerup", up);
    el.addEventListener("pointercancel", up);
    el.addEventListener("contextmenu", (e) => e.preventDefault());
  }

  // ---------- Barra de ferramentas ----------
  const ICON = {
    v: "M6 3.5l12.5 8.3-5.6 1.1 3 5.7-2.4 1.2-3-5.800L6 18z",
    p: "M4.5 19.500l1.2-4.700L16.3 4.200a1.7 1.7 0 0 1 2.4 0l1.1 1.100a1.7 1.7 0 0 1 0 2.400L9.2 18.300zM14.5 6l3.5 3.5",
    h: "M9 14.500l-2.5-2.5 9-8 5 5-8 9zM6.5 12L5 16.5 7.5 19l4.5-1.500M4 21h16",
    e: "M8.5 19l-4.3-4.300a1.5 1.5 0 0 1 0-2.100l8.4-8.400a1.5 1.5 0 0 1 2.1 0l5.1 5.100a1.5 1.5 0 0 1 0 2.100L12 19zM8.5 8.500l7 7M8.5 19.500h11",
    l: "M5 19L19 5M5 19h.01M19 5h.01",
    n: "M5 5h14v10l-4.5 4.500H5zM19 15h-4.500v4.500M8.5 9h7M8.5 12.500h4",
    undo: "M8.5 5L4.5 9l4 4M4.5 9h9.500a5 5 0 0 1 0 10H9", redo: "M15.5 5l4 4-4 4M19.5 9H10a5 5 0 0 0 0 10h5",
    trash: "M5 7h14M10 7V4.500h4V7M7 7l.8 12.500h8.400L17 7", board: "M4 5h16v11H4zM12 16v4M8.5 20h7", x: "M7 7l10 10M17 7L7 17",
  };
  const NAME = { v: "Mão: usar a página", p: "Caneta", h: "Marca-texto", e: "Borracha", l: "Linha reta", n: "Nota de texto" };
  const COLORS = { p: ["#111111", "#1D4ED8", "#D70015", "#1B8A3A", "#8E44AD", "#FFFFFF"], h: ["#FFE100", "#7BEA5A", "#5AC8FA", "#FF8AD8", "#FFB340"] };
  const SIZES = { p: [1.2, 2.2, 4], h: [9, 15, 24] };
  const CSS = `
    .dock { position: absolute; left: 50%; bottom: 16px; transform: translateX(-50%); display: flex; align-items: center; gap: 2px; padding: 5px; border-radius: 24px; max-width: calc(100% - 16px);
      background: rgba(250,250,252,.92); color: #1d1d1f; box-shadow: 0 0 0 .5px rgba(0,0,0,.14), 0 8px 30px rgba(0,0,0,.2); font: 13px "Segoe UI", system-ui, sans-serif; user-select: none; -webkit-user-select: none; pointer-events: auto; touch-action: none; }
    .dock button { all: unset; box-sizing: border-box; width: 36px; height: 36px; border-radius: 18px; display: grid; place-items: center; cursor: default; flex: none; }
    .dock button { transition: background .12s, transform .3s cubic-bezier(.3, 1.7, .5, 1); } .dock button:active { transform: scale(.86); transition-duration: .06s; } @media (prefers-reduced-motion: reduce) { .dock button { transition: none; } }
    .dock button:hover { background: rgba(0,0,0,.07); } .dock button:focus-visible { outline: 2px solid #0a84ff; }
    .dock button.on { background: #1d1d1f; color: #fff; } .dock button.ask { background: #d70015; color: #fff; }
    .dock svg { width: 20px; height: 20px; fill: none; stroke: currentColor; stroke-width: 1.6; stroke-linecap: round; stroke-linejoin: round; }
    .dock i { width: 1px; height: 22px; margin: 0 5px; background: rgba(0,0,0,.14); flex: none; }
    .dock .c { width: 28px; } .dock .c::before { content: ""; width: 18px; height: 18px; border-radius: 50%; background: var(--c); box-shadow: inset 0 0 0 1px rgba(0,0,0,.22); }
    .dock .c.on { background: none; box-shadow: inset 0 0 0 2px #1d1d1f; } .dock .s { width: 28px; } .dock .s::before { content: ""; width: var(--s); height: var(--s); border-radius: 50%; background: currentColor; }
    .dock span { display: contents; } .dock[hidden], .dock [hidden] { display: none; }
    @media (max-width: 720px) { .dock button { width: 31px; height: 32px; } .dock .c, .dock .s { width: 23px; } .dock i { margin: 0 2px; } }`;

  /** Monta a barra sem innerHTML, porque muitos sites proíbem isso. */
  function dock(root, { tools, first = "v", picked, undo, redo, clear, extra = [], memory }) {
    const sheet = new CSSStyleSheet();
    sheet.replaceSync(CSS);
    root.adoptedStyleSheets = [...root.adoptedStyleSheets, sheet];
    const el = document.createElement("div");
    el.className = "dock";
    el.setAttribute("role", "toolbar");
    el.setAttribute("aria-label", "Caneta");
    const st = { k: first, p: { c: 0, w: 1 }, h: { c: 0, w: 1 }, ...(memory?.get() ?? {}) };
    st.k = first;
    const button = (label, icon, cls, run, to = el) => {
      const b = document.createElement("button");
      b.type = "button";
      b.title = label;
      b.setAttribute("aria-label", label);
      b.className = cls;
      if (icon) {
        const s = document.createElementNS(SVG, "svg"), p = document.createElementNS(SVG, "path");
        s.setAttribute("viewBox", "0 0 24 24");
        p.setAttribute("d", icon);
        s.append(p);
        b.append(s);
      }
      b.addEventListener("click", (e) => { e.stopPropagation(); run(b); });
      to.append(b);
      return b;
    };
    const line = (to = el) => to.append(document.createElement("i"));
    const kind = () => (st.k === "h" ? "h" : "p");
    const marks = tools.map((k) => [k, button(NAME[k], ICON[k], "", () => pick(k))]);
    const opts = document.createElement("span");
    el.append(opts);
    const paint = () => {
      for (const [k, b] of marks) { b.classList.toggle("on", k === st.k); b.setAttribute("aria-pressed", k === st.k); }
      opts.replaceChildren();
      if (!"phln".includes(st.k)) return;
      const t = kind();
      line(opts);
      COLORS[t].forEach((c, i) => button("Cor " + (i + 1), "", "c" + (st[t].c === i ? " on" : ""), () => { st[t].c = i; paint(); picked(st.k); }, opts).style.setProperty("--c", c));
      line(opts);
      SIZES[t].forEach((_, i) => button(["Fina", "Média", "Grossa"][i], "", "s" + (st[t].w === i ? " on" : ""), () => { st[t].w = i; paint(); picked(st.k); }, opts).style.setProperty("--s", `${5 + i * 4}px`));
      memory?.set(st);
    };
    const pick = (k) => { st.k = k; paint(); picked(k); };
    line();
    button("Desfazer (Ctrl+Z)", ICON.undo, "", undo);
    button("Refazer (Ctrl+Y)", ICON.redo, "", redo);
    button("Apagar tudo", ICON.trash, "", (b) => {
      if (b.classList.contains("ask")) { b.classList.remove("ask"); b.title = "Apagar tudo"; return clear(); }
      b.classList.add("ask");
      b.title = "Clique de novo para apagar tudo";
      setTimeout(() => b.classList.remove("ask"), 3000);
    });
    const more = extra.map(([label, icon, run]) => button(label, ICON[icon], "", run));
    root.append(el);
    paint();
    return { el, pick, more, get k() { return st.k; }, tool: () => ({ k: st.k, c: COLORS[kind()][st[kind()].c], w: SIZES[kind()][st[kind()].w] }) };
  }

  return { draw, near, thick, Notes, bind, dock, COLORS, ICON };
})();
