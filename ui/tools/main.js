import {
  $,
  ctx,
  node,
  box,
  button,
  codeButton,
  hint,
  t,
  watchRows,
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
import { initComparison } from "./conflicts.js";
import { assistant } from "./ai.js";

const tools = {
  assistant: ["Viter AI", "Viter AI", assistant],
  files: ["Файли", "Files", files],
  rename: ["Перейменування", "Rename", rename],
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
const icons = {
  assistant: "star",
  files: "files",
  rename: "pencil",
  queue: "copy",
  sync: "folder-sync",
  rules: "list-filter",
  history: "history",
  git: "layers",
  editor: "file-text",
  json: "file-code",
  sqlite: "file-spreadsheet",
  hex: "square-stack",
  console: "command",
  plugins: "package-open",
  scan: "folder-search",
  drives: "hard-drive",
  smart: "heart",
};
function icon(id) {
  const image = node("i", "command-icon");
  image.setAttribute("aria-hidden", "true");
  image.style.setProperty("--custom-icon", `url("icons/${id}.svg")`);
  image.style.setProperty("--standard-icon", `url("icons/standard/${id}.svg")`);
  return image;
}
let current,
  dialog,
  leaving = false;
async function leave() {
  if (leaving) return false;
  if (!current) return true;
  if (current.busy) {
    fail(
      t(
        "Дочекайтеся завершення операції.",
        "Wait for the operation to finish.",
      ),
    );
    return false;
  }
  if (
    current.dirty &&
    !confirm(t("Відкинути незбережені зміни?", "Discard unsaved changes?"))
  )
    return false;
  const old = current;
  current = null;
  leaving = true;
  try {
    await old.cleanup?.();
  } finally {
    leaving = false;
  }
  return true;
}
async function close() {
  if (!(await leave())) return false;
  dialog.close();
  dialog.replaceChildren();
  return true;
}
async function show(id, target) {
  const previousRail = $("#workbench .wb-rail");
  if (!(await leave())) return;
  const { path, file, dir } = ctx();
  const folder =
    dir === "true" && file
      ? file
      : path.startsWith("@") && file
        ? file.slice(0, Math.max(3, file.lastIndexOf("\\")))
        : path;
  const [uk, en, render, needsFile] = tools[id];
  const title =
    target || (needsFile || id === "plugins" ? file : folder) || path;
  const rail = box("wb-rail");
  rail.setAttribute("role", "navigation");
  rail.ariaLabel = t("Інструменти", "Tools");
  const content = box("wb-stack", hint("Завантаження…", "Loading…"));
  const err = box("wb-error");
  err.id = "wb-error";
  err.hidden = true;
  err.setAttribute("role", "alert");
  // The selection can contain tens of thousands of paths. Only ask Wasm
  // to serialize it for tools that actually operate on the selection.
  let paths;
  const v = {
    get paths() {
      if (!paths) {
        const selection = $("#tool-selection");
        selection.dispatchEvent(new Event("input", { bubbles: true }));
        paths = JSON.parse(selection.value || "[]");
        selection.value = "";
      }
      return paths;
    },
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
    if (key === "git" || key === "scan" || key === "assistant")
      rail.append(
        node(
          "small",
          "",
          key === "assistant"
            ? t("Інструменти", "Tools")
            : key === "git"
              ? t("Розробка", "Development")
              : t("Сховище", "Storage"),
        ),
      );
    const btn = button(
      t(a, b),
      () => {
        if (key !== id || target) return show(key);
      },
      key === id ? "on" : "",
    );
    btn.prepend(icon(icons[key]));
    if (key === id) btn.ariaCurrent = "page";
    else btn.tabIndex = -1;
    btn.dataset.tool = key;
    rail.append(btn);
  }
  // Tab goes straight to the actions. Arrow keys browse the tool list
  // without triggering costly scans or discarding an unsaved editor.
  rail.onkeydown = (event) => {
    if (!event.target.dataset.tool) return;
    const buttons = [...rail.querySelectorAll("[data-tool]")];
    const index = buttons.indexOf(event.target);
    const next = {
      ArrowDown: (index + 1) % buttons.length,
      ArrowUp: (index + buttons.length - 1) % buttons.length,
      Home: 0,
      End: buttons.length - 1,
    }[event.key];
    if (next === undefined) return;
    event.preventDefault();
    buttons[next].focus();
  };
  const code = codeButton(folder);
  code.className = "wb-code-link";
  code.prepend(icon("external-link"));
  code.title = t("Відкрити папку у VS Code", "Open folder in VS Code");
  rail.append(code);
  const where = node("span", "wb-path", title);
  where.title = title;
  const closeButton = button(icon("x"), close, "wb-close");
  closeButton.ariaLabel = t("Закрити", "Close");
  closeButton.title = closeButton.ariaLabel + " · Esc";
  const head = box("wb-head", node("strong", "", t(uk, en)), where);
  dialog.ariaLabel = t(uk, en);
  if (id === "scan")
    head.append(
      button(t("Відкрити папку", "Open folder"), async () => {
        if (await close()) bridge(title);
      }),
    );
  head.append(closeButton);
  const scroll = previousRail?.scrollTop || 0;
  dialog.replaceChildren(rail, box("wb-main", head, err, content));
  if (!dialog.open) dialog.showModal();
  rail.scrollTop = scroll;
  const active = rail.querySelector(".on");
  active.focus({ preventScroll: true });
  active.scrollIntoView({ block: "nearest" });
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
      v.set(button(t("Повторити", "Try again"), () => show(id, target)));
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
  initComparison();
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
