// Menu do Orla. O núcleo (Rust) diz o que mostrar; aqui se desenha e se avisa o que foi escolhido.
{
  const { invoke } = window.__TAURI__.core;
  const m = document.getElementById("m");
  const I = {
    "new-tab": "M12 5.5v13M5.5 12h13", "new-private": "M4 13.5h16M6.5 13.5L8 6.5h8l1.5 7M9.5 17a2 2 0 1 1-4 0 2 2 0 0 1 4 0M18.5 17a2 2 0 1 1-4 0 2 2 0 0 1 4 0M9.5 16.7c1.5-1 3.5-1 5 0",
    reopen: "M8.5 5L4.5 9l4 4M4.5 9h9.5a5 5 0 0 1 0 10H9", "open-pdf": "M7 4h7l4 4v12H7zM14 4v4h4M10 12.5h5M10 15.8h5",
    ink: "M4.5 19.5l1.2-4.7L16.3 4.2a1.7 1.7 0 0 1 2.4 0l1.1 1.1a1.7 1.7 0 0 1 0 2.4L9.2 18.3zM14.5 6l3.5 3.5",
    bookmark: "M12 4l2.45 5.05 5.55.78-4.03 3.9.97 5.52L12 16.62l-4.94 2.63.97-5.52L4 9.83l5.55-.78z",
    reading: "M3.5 14.5a3.5 3.5 0 1 0 7 0 3.5 3.5 0 1 0-7 0M13.5 14.5a3.5 3.5 0 1 0 7 0 3.5 3.5 0 1 0-7 0M10.5 14c.8-.9 2.2-.9 3 0M3.7 13.5L6 7M20.3 13.5L18 7",
    "save-page": "M12 5v9.5M7.8 10.8L12 15l4.2-4.2M5.5 19h13", "install-app": "M5 5h5.5v5.5H5zM13.5 5H19v5.5h-5.5zM5 13.5h5.5V19H5zM16.25 13.5V19M13.5 16.25H19",
    print: "M7.5 9V4.5h9V9M7.5 16H5V9.5h14V16h-2.5M7.5 13.5h9v6h-9z", zoom: "M5 10.5a5.5 5.5 0 1 0 11 0 5.5 5.5 0 1 0-11 0M15 15l4.5 4.5",
    "show-history": "M12 4a8 8 0 1 0 0 16 8 8 0 0 0 0-16M12 7.5V12l3 2", "show-downloads": "M12 7.5v6M9.3 11L12 13.7 14.7 11M8.5 16.5h7M4 12a8 8 0 1 0 16 0 8 8 0 1 0-16 0",
    "show-extensions": "M5 8.5h4a2.2 2.2 0 1 1 4.2 0H17v4a2.2 2.2 0 1 1 0 4.2V20H5z",
    settings: "M4 7.5h8.5M17.5 7.5H20M15 5v5M4 16.5h2.5M11.5 16.5H20M9 14v5",
    "google-account": "M12 12a3.8 3.8 0 1 0 0-7.6 3.8 3.8 0 0 0 0 7.6M5 20c.6-3.7 3.3-5.5 7-5.5s6.4 1.8 7 5.5", "google-logout": "M10 5H5v14h5M14 8l4 4-4 4M9.5 12H18",
  };
  const KEY = "M4 15.500a3.7 3.7 0 1 0 7.400 0 3.7 3.7 0 1 0-7.400 0M10.400 12.900L18.500 4.800M15.400 7.900l2.600 2.600M18.500 4.800l1.500 1.500";
  const svg = (id) => `<svg viewBox="0 0 24 24" aria-hidden="true"><path d="${I[id] ?? (id.startsWith("login-") ? KEY : "")}"/></svg>`;
  const esc = (s) => s.replace(/[&<>"']/g, (c) => `&#${c.charCodeAt(0)};`);
  const draw = ({ items }) => {
    m.innerHTML = items.map((i) => i === null ? "<hr>" : i.id === "zoom"
      ? `<div class="z"${i.on ? "" : " data-off"}>${svg("zoom")}<b>Zoom</b><span><button data-z="zoom-out" aria-label="Diminuir">−</button><button data-z="zoom-reset" title="Voltar ao normal">${i.keys}</button><button data-z="zoom-in" aria-label="Aumentar">+</button></span></div>`
      : `<button class="i" role="menuitem" data-id="${i.id}"${i.on ? "" : " disabled"}>${svg(i.id)}<b>${esc(i.text)}</b><small>${esc(i.keys)}</small></button>`).join("");
  };
  const hide = () => invoke("menu_hide");
  /** O Orla chama ao abrir. Só mostra depois de desenhar, para não piscar. */
  window.go = async () => {
    const d = await invoke("menu_get");
    document.documentElement.dataset.theme = d.dark ?? matchMedia("(prefers-color-scheme: dark)").matches ? "dark" : "light";
    draw(d);
    m.classList.remove("in");
    await invoke("menu_show", { height: m.offsetHeight + 32 });
    void m.offsetWidth;
    m.classList.add("in");
    m.focus();
  };
  document.addEventListener("click", async (e) => {
    const z = e.target.closest("[data-z]"), b = e.target.closest("[data-id]");
    if (z) {
      await invoke("action", { name: z.dataset.z });
      const n = (await invoke("menu_get")).items.find((i) => i?.id === "zoom");
      m.querySelector('[data-z="zoom-reset"]').textContent = n.keys;
    } else if (b && !b.disabled) {
      // Deixa ver o toque antes de sumir.
      setTimeout(async () => { await hide(); invoke("action", { name: b.dataset.id }); }, 70);
    } else if (!e.target.closest("#m")) hide();
  });
  document.addEventListener("keydown", (e) => {
    const all = [...m.querySelectorAll("button:not([disabled])")], i = all.indexOf(document.activeElement);
    if (e.key === "Escape") hide();
    else if (e.key === "ArrowDown") all[(i + 1) % all.length].focus();
    else if (e.key === "ArrowUp") all[(i <= 0 ? all.length : i) - 1].focus();
    else return;
    e.preventDefault();
  });
  document.addEventListener("contextmenu", (e) => e.preventDefault());
  window.go();
}
