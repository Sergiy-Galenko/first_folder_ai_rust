export const $ = (s) => document.querySelector(s);
export const ctx = () => $("#tool-context")?.dataset || {};
export const t = (uk, en) => (ctx().en === "true" ? en : uk);
export const name = (p) => p.split("\\").pop() || p;
export const size = (n) => {
  const base = ctx().binary === "true" ? 1024 : 1000;
  const units =
    base === 1024
      ? ["B", "KiB", "MiB", "GiB", "TiB", "PiB"]
      : t(
          ["Б", "КБ", "МБ", "ГБ", "ТБ", "ПБ"],
          ["B", "KB", "MB", "GB", "TB", "PB"],
        );
  if (!n) return "0 " + units[0];
  const i = Math.min(5, Math.floor(Math.log(n) / Math.log(base)));
  return (
    (n / base ** i).toLocaleString(t("uk-UA", "en-US"), {
      maximumFractionDigits: 1,
    }) +
    " " +
    units[i]
  );
};
export function node(tag, cls, ...parts) {
  const e = document.createElement(tag);
  if (cls) e.className = cls;
  e.append(...parts);
  return e;
}
export const box = (cls, ...parts) => node("div", cls, ...parts);
export const row = (...parts) => box("wb-row", ...parts);
export const pre = (s) => node("pre", "wb-code", s);
export const hint = (uk, en) => box("wb-hint", t(uk, en));
export function button(label, fn, cls = "") {
  const e = node("button", cls, label);
  e.type = "button";
  e.onclick = async () => {
    if (e.ariaBusy === "true") return;
    e.ariaBusy = "true";
    const status = $("#wb-error");
    if (status) status.hidden = true;
    try {
      await fn();
    } catch (err) {
      // A delayed response must not replace an error in another tool.
      if (status === $("#wb-error")) fail(err);
    } finally {
      e.ariaBusy = "false";
    }
  };
  return e;
}
// Localize diagnostics only. User filenames and the contents of previews may contain separators.
export function diagnostic(err) {
  const message = err instanceof Error ? err.message : String(err ?? "");
  const delimiter = message.includes("|") ? "|" : " • ";
  const index = message.indexOf(delimiter);
  return index < 0 ? message : t(message.slice(0,index),message.slice(index + delimiter.length)).trim();
}
export function fail(err) {
  const status = $("#wb-error");
  if (status) {
    status.hidden = false;
    status.textContent = diagnostic(err);
  }
}
export const rpc = async (req) =>
  JSON.parse(
    await window.__TAURI__.core.invoke("request", {
      payload: JSON.stringify(req),
    }).catch((err) => { throw diagnostic(err); }),
  );
export const run = (kind, opts = {}) => rpc({ Tool: { kind, ...opts } });
export const flow = (op, opts = {}) => rpc({ Flow: { op, ...opts } });
let hasCode;
export function codeButton(path) {
  const launch = button("VS Code", () => run("Code", { path }));
  launch.hidden = true;
  hasCode ??= rpc("CodeAvailable").catch(() => false);
  hasCode.then((available) => (launch.hidden = !available));
  return launch;
}
export function bridge(path = "") {
  const i = $("#tool-go");
  i.value = path;
  i.dispatchEvent(new Event("change", { bubbles: true }));
}
export function table(head, rows) {
  const tbl = node(
    "table",
    "wb-table",
    node("thead", "", node("tr", "", ...head.map((s) => node("th", "", s)))),
  );
  const body = node("tbody", "");
  for (const r of rows)
    body.append(node("tr", "", ...r.map((x) => node("td", "", x))));
  tbl.append(body);
  return box("wb-scroll", tbl);
}
export function pager(prev, next, label) {
  const a = button("‹", prev || (() => {})),
    b = button("›", next || (() => {}));
  a.disabled = !prev;
  b.disabled = !next;
  a.ariaLabel = a.title = t("Попередня сторінка", "Previous page");
  b.ariaLabel = b.title = t("Наступна сторінка", "Next page");
  const indicator = node("span", "wb-hint", label);
  indicator.setAttribute("role", "status");
  return row(a, indicator, b);
}
export function field(value, placeholder = "") {
  const i = node("input", "wb-input");
  i.value = value;
  i.placeholder = placeholder;
  return i;
}
// File rows are virtualized by Leptos. Reapply annotations only after list changes.
let marks = new Map(),
  sizes = {},
  hadMarks = false,
  hasSizes = false,
  scheduled = false;
export function gitMarks(files) {
  marks = new Map(files.map(([xy, _, path]) => [path.toLowerCase(), xy]));
  paint();
}
export function folderSizes(data) {
  sizes = data;
  hasSizes = Object.keys(data).length > 0;
  paint();
}
function paint() {
  if (scheduled || (!marks.size && !hadMarks && !hasSizes)) return;
  scheduled = true;
  requestAnimationFrame(() => {
    scheduled = false;
    for (const el of document.querySelectorAll(".item[data-row]")) {
      const xy = marks.get(el.title.toLowerCase());
      if (xy) {
        el.dataset.git = xy.trim();
        el.dataset.state = xy.includes("D")
          ? "del"
          : /[A?]/.test(xy)
            ? "add"
            : "mod";
      } else if (el.hasAttribute("data-git")) {
        delete el.dataset.git;
        delete el.dataset.state;
      }
      if (!hasSizes || el.dataset.folder !== "true") continue;
      const cell = el.querySelector(".size");
      if (cell && Object.hasOwn(sizes, el.title)) {
        const label = "≈ " + size(sizes[el.title]);
        if (cell.textContent !== label) {
          cell.textContent = label;
          cell.title = t("Під час останнього аналізу", "At last scan");
        }
      }
    }
    hadMarks = marks.size > 0;
  });
}
export function watchRows() {
  for (const list of document.querySelectorAll(".list"))
    new MutationObserver(paint).observe(list, {
      childList: true,
      subtree: true,
    });
}
