// Keep the system frame unless the native window accepted custom decorations.
export function init_chrome() {
  const main = document.querySelector("main");
  const win = window.__TAURI__?.window?.getCurrentWindow();
  if (!win || !main) return;
  let busy = false;
  let requested;
  const update = async () => {
    requested = main.dataset.desktop === "macos";
    if (busy) return;
    busy = true;
    try {
      while (requested !== main.hasAttribute("data-traffic")) {
        const frameless = requested;
        await win.setDecorations(!frameless);
        main.toggleAttribute("data-traffic", frameless);
      }
    } catch (err) {
      console.warn("Viter window frame", err);
    } finally {
      busy = false;
    }
  };
  new MutationObserver(update).observe(main, {attributes:true, attributeFilter:["data-desktop"]});
  update();
  const controls = {
    minimize: () => win.minimize(),
    maximize: () => win.toggleMaximize(),
    close: () => win.close(),
  };
  main.addEventListener("click", e => {
    const button = e.target.closest("button[data-window]");
    if (!button || !main.hasAttribute("data-traffic")) return;
    controls[button.dataset.window]?.().catch(console.warn);
  });
  main.addEventListener("mousedown", e => {
    if (!main.hasAttribute("data-traffic") || e.button !== 0 ||
        !e.target.matches("aside > header,article > header,article > header > .grow,article > nav,.drag-space")) return;
    e.preventDefault();
    (e.detail === 2 ? win.toggleMaximize() : win.startDragging()).catch(console.warn);
  });
}
