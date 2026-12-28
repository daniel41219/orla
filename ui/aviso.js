// Aviso de download. O núcleo chama `go()` quando algo muda; aqui se decide o que mostrar e por quanto tempo.
{
  const { invoke } = window.__TAURI__.core;
  const c = document.getElementById("c");
  const esc = (s) => String(s).replace(/[&<>"']/g, (x) => `&#${x.charCodeAt(0)};`);
  const START = 4500, END = 7000; // quanto fica na tela ao começar e ao terminar
  const seen = new Map(); // id -> { state, until, t, got, speed }
  let open = false, over = false, timer = 0, busy = false, again = false;

  const size = (n) => n < 1e6 ? `${Math.ceil(n / 1e3)} KB` : n < 1e9 ? `${(n / 1e6).toLocaleString("pt-BR", { maximumFractionDigits: 1 })} MB` : `${(n / 1e9).toLocaleString("pt-BR", { maximumFractionDigits: 2 })} GB`;
  const left = (s) => s < 60 ? `${Math.max(1, Math.round(s))} s` : s < 3600 ? `${Math.round(s / 60)} min` : `${Math.round(s / 3600)} h`;
  function text(d, m) {
    if (d.state === "done") return `Baixado${d.got ? ` · ${size(d.got)}` : ""} · na pasta Downloads`;
    if (d.state === "canceled") return "Download cancelado";
    if (d.state === "failed") return "Não foi concluído. Tente baixar de novo";
    if (!d.total) return d.got ? `Baixando · ${size(d.got)}` : "Baixando…";
    const wait = m.speed > 0 && d.got < d.total ? ` · ${left((d.total - d.got) / m.speed)}` : "";
    return `${Math.floor(d.got / d.total * 100)}% · ${size(d.got)} de ${size(d.total)}${wait}`;
  }
  const row = (d) => `<div class="d" data-id="${d.id}"><svg class="ic" viewBox="0 0 48 48" aria-hidden="true"><circle class="t" cx="24" cy="24" r="20"/><circle class="p" cx="24" cy="24" r="20"/>
    <path class="arrow" d="M24 14v13M18.500 21.800L24 27.300l5.500-5.500"/><path class="tray" d="M17 32.500h14"/><circle class="burst" cx="24" cy="24" r="23"/><circle class="fill" cx="24" cy="24" r="21.500"/><path class="ok" d="M15.500 24.800l5.800 5.800L33 18.500"/><path class="no" d="M24 14.500v12M24 32.500v.2"/></svg>
    <div class="tx"><b title="${esc(d.name)}">${esc(d.name)}</b><small></small></div><button class="x" data-x aria-label="Fechar aviso" title="Fechar aviso"><svg viewBox="0 0 24 24"><path d="M6 6l12 12M18 6L6 18"/></svg></button><div class="bts" hidden></div></div>`;

  function draw(list) {
    for (const el of [...c.children]) if (!list.some((d) => d.id === +el.dataset.id)) el.remove();
    for (const d of list) {
      let el = c.querySelector(`[data-id="${d.id}"]`);
      if (!el) { c.insertAdjacentHTML("afterbegin", row(d)); el = c.firstElementChild; }
      const m = seen.get(d.id), p = el.querySelector(".p"), b = el.querySelector(".bts");
      el.querySelector("small").textContent = text(d, m);
      p.classList.toggle("any", d.state === "active" && !d.total);
      p.style.strokeDashoffset = d.total ? 126 * (1 - Math.min(1, d.got / d.total)) : "";
      el.classList.toggle("done", d.state === "done");
      el.classList.toggle("bad", d.state === "failed" || d.state === "canceled");
      const html = d.state === "done" ? '<button class="go1" data-do="open">Abrir</button><button data-do="show">Mostrar na pasta</button>' : d.state === "active" ? '<button data-do="cancel">Cancelar</button>' : "";
      if (b.dataset.s !== d.state) { b.dataset.s = d.state; b.innerHTML = html; b.hidden = !html; }
    }
  }
  async function hide() {
    if (!open) return;
    open = false;
    c.classList.replace("in", "out");
    await new Promise((r) => setTimeout(r, 310));
    if (!open) await invoke("card_hide");
  }
  async function step() {
    const { items, dark } = await invoke("card_get"), now = Date.now();
    document.documentElement.dataset.theme = dark ?? matchMedia("(prefers-color-scheme: dark)").matches ? "dark" : "light";
    for (const d of items) {
      const m = seen.get(d.id) ?? { t: now, got: d.got, speed: 0 };
      if (m.state !== d.state) { m.state = d.state; m.until = now + (d.state === "active" ? START : d.state === "canceled" ? 1800 : END); }
      if (now - m.t > 400) { const v = (d.got - m.got) / (now - m.t) * 1000; m.speed = m.speed ? m.speed * .7 + v * .3 : v; m.t = now; m.got = d.got; }
      seen.set(d.id, m);
    }
    const list = items.filter((d) => seen.get(d.id).until > now || (over && open && c.querySelector(`[data-id="${d.id}"]`))).slice(0, 3);
    clearTimeout(timer);
    if (!list.length) return hide();
    draw(list);
    const height = c.offsetHeight + 32;
    // Em tela cheia o núcleo não mostra: nada de aviso por cima do vídeo.
    if (await invoke("card_show", { height }) && !open) { c.className = ""; void c.offsetWidth; c.className = "in"; open = true; }
    timer = setTimeout(go, over ? 500 : Math.max(60, Math.min(...list.map((d) => seen.get(d.id).until)) - Date.now() + 20));
  }
  const go = window.go = async () => {
    if (busy) { again = true; return; }
    busy = true;
    try { do { again = false; await step(); } while (again); } finally { busy = false; }
  };
  c.onmouseenter = () => { over = true; };
  c.onmouseleave = () => { over = false; for (const m of seen.values()) if (m.until > 0) m.until = Math.max(m.until, Date.now() + 1500); go(); };
  c.addEventListener("click", async (e) => {
    const b = e.target.closest("button"); if (!b) return;
    const id = +b.closest(".d").dataset.id, what = b.dataset.do;
    if (what === "cancel") return invoke("download_cancel", { id });
    over = false;
    if (what) { const err = await invoke("download_open", { id, folder: what === "show" }).then(() => "", String); if (err) { b.closest(".d").querySelector("small").textContent = err; return; } }
    seen.get(id).until = 0;
    go();
  });
  document.addEventListener("contextmenu", (e) => e.preventDefault());
  go();
}
