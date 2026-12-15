import {
  $,
  ctx,
  node,
  box,
  button,
  row,
  hint,
  t,
  watchRows,
  run,
  bridge,
  fail,
} from "./base.js";
import {
  git,
  editor,
  json,
  hex,
  sqlite,
  consoleView,
  plugins,
  refreshMarks,
} from "./developer.js";
import { drives, smart, scan, sample } from "./disks.js";
import {
  files,
  rename,
  queue,
  sync,
  rules,
  history,
  monitor,
} from "./files.js";
import { assistant } from "./ai.js";

const tools = {
  assistant: ["Viter AI", "Viter AI", assistant],
  files: ["Файли", "Files", files],
  rename: ["Назви", "Rename", rename],
  queue: ["Черга", "Queue", queue],
  sync: ["Синхронізація", "Sync", sync],
  rules: ["Правила", "Rules", rules],
  history: ["Історія", "History", history],
  git: ["Git", "Git", git],
  editor: ["Редактор", "Editor", editor, true],
  json: ["JSON", "JSON", json, true],
  sqlite: ["SQLite", "SQLite", sqlite, true],
  hex: ["HEX", "HEX", hex, true],
  console: ["PowerShell", "PowerShell", consoleView],
  plugins: ["Плагіни", "Plugins", plugins],
  scan: ["Аналіз", "Analyze", scan],
  drives: ["Диски", "Drives", drives],
  smart: ["SMART", "SMART", smart],
};
let current, dialog;
async function leave() {
  if (!current) return true;
  if (current.busy) return false;
  if (
    current.dirty &&
    !confirm(t("Відкинути незбережені зміни?", "Discard unsaved changes?"))
  )
    return false;
  const old = current;
  current = null;
  await old.cleanup?.();
  return true;
}
async function close() {
  if (await leave()) dialog.close();
}
async function show(id, target) {
  if (!(await leave())) return;
  const { path, file, dir } = ctx();
  const folder =
    dir === "true" && file
      ? file
      : path.startsWith("@") && file
        ? file.slice(0, file.lastIndexOf("\\"))
        : path;
  const [uk, en, render, needsFile] = tools[id];
  const title =
    target || (needsFile || id === "plugins" ? file : folder) || path;
  const rail = box("wb-rail");
  const content = box("wb-stack", hint("Завантаження…", "Loading…"));
  const err = box("wb-error");
  err.id = "wb-error";
  err.hidden = true;
  err.setAttribute("role", "alert");
  const selection = $("#tool-selection");
  selection.dispatchEvent(new Event("input", { bubbles: true }));
  const paths = JSON.parse(selection.value || "[]");
  const v = {
    paths,
    path,
    close,
    folder,
    file: dir === "true" ? "" : file,
    target,
    live: () => current === v,
    switch: show,
    set(...children) {
      if (v.live()) {
        err.hidden = true;
        content.replaceChildren(...children);
      }
    },
  };
  current = v;
  for (const [key, [a, b]] of Object.entries(tools)) {
    if (key === "git" || key === "scan")
      rail.append(
        node(
          "small",
          "",
          key === "git"
            ? t("Розробка", "Development")
            : t("Сховище", "Storage"),
        ),
      );
    const btn = button(t(a, b), () => show(key), key === id ? "on" : "");
    btn.dataset.tool = key;
    rail.append(btn);
  }
  rail.append(button("VS Code ↗", () => run("Code", { path: folder })));
  const where = node("span", "wb-path", title);
  where.title = title;
  const closeButton = button("×", close, "wb-close");
  closeButton.ariaLabel = t("Закрити", "Close");
  const head = box("wb-head", node("strong", "", t(uk, en)), where);
  if (id === "scan")
    head.append(
      button(t("Відкрити папку", "Open folder"), async () => {
        await close();
        bridge(title);
      }),
    );
  head.append(closeButton);
  dialog.replaceChildren(rail, box("wb-main", head, err, content));
  if (!dialog.open) dialog.showModal();
  rail.querySelector(".on")?.focus({ preventScroll: true });
  try {
    if (needsFile && !v.file) {
      v.set(
        hint(
          "Виберіть файл у списку й знову відкрийте інструмент.",
          "Select a file in the list and reopen this tool.",
        ),
      );
      return;
    }
    await render(v);
  } catch (e) {
    if (v.live()) {
      v.set();
      fail(e);
    }
  }
}
function init() {
  dialog = $("#workbench");
  if (!dialog || !ctx().path) {
    setTimeout(init, 100);
    return;
  }
  watchRows();
  for (const event of [
    "keydown",
    "mousedown",
    "mouseup",
    "mousemove",
    "change",
    "click",
    "contextmenu",
    "wheel",
    "auxclick",
  ])
    dialog.addEventListener(event, (e) => e.stopPropagation());
  dialog.oncancel = (e) => {
    e.preventDefault();
    close().catch(fail);
  };
  window.addEventListener("beforeunload", (e) => {
    if (current?.dirty || current?.busy) {
      e.preventDefault();
      e.returnValue = true;
    }
  });
  document.addEventListener(
    "click",
    (e) => {
      const btn = e.target.closest(
        "#developer,#storage,#files-tool,#ai-tool,#queue-tool,#batch-rename",
      );
      if (!btn) return;
      const next = {
        "files-tool": "files",
        "ai-tool": "assistant",
        "queue-tool": "queue",
        "batch-rename": "rename",
      }[btn.id];
      if (next) {
        show(next).catch(fail);
        return;
      }
      const ext = ctx().file.split(".").pop().toLowerCase();
      const id =
        btn.id === "storage"
          ? "scan"
          : ctx().dir === "true" || !ctx().file
            ? "git"
            : ext === "json"
              ? "json"
              : ["sqlite", "db", "sqlite3"].includes(ext)
                ? "sqlite"
                : ["exe", "dll", "bin"].includes(ext)
                  ? "hex"
                  : "editor";
      show(id).catch(fail);
    },
    true,
  );
  let last = "",
    timer;
  new MutationObserver(() => {
    const { path, rev } = ctx();
    if (!path || last === path + rev) return;
    last = path + rev;
    clearTimeout(timer);
    timer = setTimeout(() => refreshMarks(path), 700);
  }).observe($("nav"), { childList: true, subtree: true });
  const update = () => sample().catch(() => {});
  update();
  monitor();
  setInterval(update, 60000);
}
init();
