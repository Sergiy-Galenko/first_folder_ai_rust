import { $, box, button, node, rpc, size, t, name } from "./base.js";

// Use the same two-file comparison for the sidebar and batch operations.
// The plan remains unchanged until the user commits the selection.
function card(entry, title) {
  if (!entry) return box("pair-card", title, t("Ім’я вже є в плані", "Name already in this plan"));
  const preview = box("pair-preview", entry.dir ? t("Папка", "Folder") : entry.ext.toUpperCase());
  const filename = node("strong", "", entry.name || name(entry.path));
  const path = node("small", "", entry.path);
  path.title = entry.path;
  const card = box("pair-card", node("span", "", title), preview, filename, path,
    box("pair-meta", node("b", "", entry.size == null ? "—" : size(entry.size)), entry.modified));
  if (!entry.dir && entry.version) {
    const args = [entry.path, entry.version, entry.ext === "pdf" ? 0 : 360];
    rpc(entry.ext === "pdf" ? { Pdf: args } : { Preview: args }).then(([url, text]) => {
      if (!preview.isConnected) return;
      if (url.startsWith("data:image/")) {
        const img = node("img", "");
        img.src = url;
        img.alt = entry.name;
        preview.replaceChildren(img);
      } else if (text) preview.replaceChildren(node("pre", "", text.slice(0, 480)));
    }).catch(() => { preview.title = t("Мініатюра недоступна", "Preview unavailable"); });
  }
  return card;
}

export async function compare(id, pairs, excluded, commit) {
  if (!pairs.length || $(".conflict-dialog")) return;
  const dialog = node("dialog", "conflict-dialog");
  dialog.ariaLabel = t("Конфлікт імен", "Name conflict");
  const body = box("pair-body", t("Завантаження…", "Loading…"));
  const close = () => { dialog.close(); dialog.remove(); };
  const cancel = button(t("Скасувати", "Cancel"), close);
  dialog.append(body, cancel);
  $("main").append(dialog);
  for (const ev of ["keydown", "mousedown", "mouseup", "click", "change", "wheel", "contextmenu"])
    dialog.addEventListener(ev, e => e.stopPropagation());
  dialog.oncancel = e => { e.preventDefault(); close(); };
  dialog.showModal();
  let existing;
  try { existing = new Map(await rpc({ Conflicts: id })); }
  catch (err) { body.textContent = String(err); return; }
  if (!dialog.open) return;
  const skip = new Set(excluded);
  let index = 0;
  const check = node("input", "");
  check.type = "checkbox";
  const all = node("label", "pair-all", check, t("Застосувати до всіх конфліктів", "Apply to all conflicts"));
  all.hidden = pairs.length < 2;
  const done = button(t("Готово", "Done"), () => {
    if (check.checked) choose(!skip.has(pairs[index][0]));
    close();
    commit(skip);
  }, "primary");
  const bar = box("pair-actions", all, cancel, done);
  dialog.append(bar);
  function choose(keep) {
    for (const [i] of check.checked ? pairs : [pairs[index]]) {
      if (keep) skip.delete(i);
      else skip.add(i);
    }
    check.checked = false;
    render();
  }
  function render() {
    const [i, source, dest] = pairs[index];
    const prev = button("‹", () => { index--; render(); });
    const next = button("›", () => { index++; render(); });
    prev.disabled = !index;
    next.disabled = index === pairs.length - 1;
    prev.ariaLabel = t("Попередній", "Previous");
    next.ariaLabel = t("Наступний", "Next");
    const title = box("pair-title", node("h2", "", dialog.ariaLabel), prev,
      node("span", "", (index + 1) + " / " + pairs.length), next);
    const keep = button(t("Зберегти обидва", "Keep both"), () => choose(true));
    const omit = button(t("Пропустити", "Skip"), () => choose(false));
    keep.setAttribute("aria-pressed", !skip.has(i));
    omit.setAttribute("aria-pressed", skip.has(i));
    body.replaceChildren(title, box("pair-grid",
      card(source, t("Вхідний файл", "Incoming")),
      card(existing.get(i), t("У місці призначення", "At destination"))),
      box("pair-options", keep, omit),
      node("small", "pair-dest", skip.has(i) ? t("Цей файл залишиться на місці.", "This item will be left in place.") :
        t("Нова назва  ·  ", "New name  ·  ") + name(dest)));
  }
  render();
  done.focus();
}

export function initComparison() {
  const bridge = $("#compare-plan");
  if (!bridge) return;
  bridge.onclick = () => {
    const [id, pairs, excluded] = JSON.parse(bridge.value);
    bridge.value = "";
    compare(id, pairs, excluded, skip => {
      bridge.value = JSON.stringify([id, [...skip]]);
      bridge.dispatchEvent(new Event("change", {bubbles:true}));
    });
  };
}
