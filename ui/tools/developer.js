import {
  node,
  box,
  button,
  t,
  name,
  row,
  hint,
  pre,
  run,
  table,
  pager,
  field,
  gitMarks,
  codeButton,
  bridge,
  rpc,
  fail,
} from "./base.js";

let repository = "",
  revision = 0;
export async function refreshMarks(path) {
  if (
    !repository ||
    !(path + "\\").toLowerCase().startsWith(repository.toLowerCase() + "\\")
  )
    return;
  const id = ++revision;
  try {
    const data = await run("Git", { path });
    if (id === revision && data.root === repository) gitMarks(data.files);
  } catch {
    if (id === revision) gitMarks([]);
  }
}
export async function git(v) {
  const path = v.folder;
  const data = await run("Git", { path });
  if (!v.live()) return;
  revision++;
  repository = data.root;
  gitMarks(data.files);
  const detail = box("wb-detail");
  let request = 0;
  const log = () => {
    request++;
    list.querySelector(".on")?.classList.remove("on");
    detail.replaceChildren(
      pre(data.log || t("Ще немає комітів", "No commits yet")),
    );
  };
  const diff = async (file, staged, id) => {
    const text = await run("Diff", { path: file, staged });
    if (id !== request || !v.live()) return;
    const content = pre("");
    const lines = text.split("\n");
    for (const line of lines.slice(0, 8000))
      content.append(
        node(
          "span",
          line.startsWith("+")
            ? "plus"
            : line.startsWith("-")
              ? "minus"
              : line.startsWith("@@")
                ? "hunk"
                : "",
          line + "\n",
        ),
      );
    if (lines.length > 8000) content.append("…");
    detail.replaceChildren(content);
  };
  const list = box("wb-files");
  for (const [xy, label, file] of data.files) {
    const open = async () => {
      list.querySelector(".on")?.classList.remove("on");
      b.classList.add("on");
      detail.replaceChildren(hint("Завантаження…", "Loading…"));
      if (xy === "??") {
        const id = ++request;
        const data = await run("Text", { path: file });
        if (id !== request || !v.live()) return;
        detail.replaceChildren(pre(data.text));
        return;
      }
      const tabs = row();
      const show = async (staged) => {
        const id = ++request;
        await diff(file, staged, id);
        if (id !== request || !v.live()) return;
        detail.prepend(tabs);
      };
      if (xy[1] !== " ")
        tabs.append(
          button(t("Робочі зміни", "Working tree"), () => show(false)),
        );
      if (xy[0] !== " ")
        tabs.append(button(t("В індексі", "Staged"), () => show(true)));
      await show(xy[1] === " ");
    };
    const b = button(label, open);
    b.title = file;
    b.prepend(
      node(
        "b",
        xy.includes("D") ? "minus" : /[A?]/.test(xy) ? "plus" : "hunk",
        xy.trim(),
      ),
    );
    list.append(b);
  }
  log();
  if (!data.files.length) list.append(hint("Змін немає", "Clean working tree"));
  v.set(
    row(
      node("b", "", data.branch + " · " + data.files.length),
      button(t("Історія", "History"), log),
      button(t("Оновити", "Refresh"), () => v.switch("git")),
      codeButton(data.root),
    ),
    box("wb-split", list, detail),
  );
}
export async function editor(v) {
  const path = v.file;
  const data = await run("Text", { path });
  const area = node("textarea", "wb-edit");
  area.ariaLabel = name(path);
  area.spellcheck = false;
  const bom = data.text.startsWith("\uFEFF") ? "\uFEFF" : "";
  const newline = data.text.includes("\r\n") ? "\r\n" : "\n";
  area.value = data.text.slice(bom.length);
  let original = area.value;
  const status = node("small", "");
  const update = () => {
    v.dirty = area.value !== original;
    save.disabled = !v.dirty || v.busy;
    status.textContent =
      (v.dirty ? "●  " : "") +
      area.value.length +
      " · UTF-8 · " +
      (newline === "\n" ? "LF" : "CRLF");
  };
  async function commit() {
    if (!v.dirty || v.busy) return;
    v.busy = true;
    area.readOnly = true;
    update();
    try {
      data.digest = await run("Write", {
        path,
        digest: data.digest,
        text: bom + area.value.replaceAll("\n", newline),
      });
      original = area.value;
      bridge();
    } finally {
      v.busy = false;
      area.readOnly = false;
      update();
    }
  }
  const save = button(t("Зберегти", "Save") + "  Ctrl+S", commit, "primary");
  area.oninput = update;
  area.onkeydown = (e) => {
    if (e.ctrlKey && e.code === "KeyS") {
      e.preventDefault();
      commit().catch(fail);
    }
    if (e.key === "Tab" && !e.shiftKey) {
      e.preventDefault();
      area.setRangeText("    ", area.selectionStart, area.selectionEnd, "end");
      update();
    }
  };
  update();
  v.set(row(save, status, codeButton(path)), area);
  area.focus();
}
function tree(key, value) {
  if (!value || typeof value !== "object")
    return box(
      "wb-leaf",
      node("b", "", key + "  "),
      node(
        "span",
        typeof value === "string" ? "plus" : "hunk",
        JSON.stringify(value),
      ),
    );
  const keys = Object.keys(value);
  const details = node(
    "details",
    "",
    node(
      "summary",
      "",
      key +
        "  " +
        (Array.isArray(value)
          ? "[" + keys.length + "]"
          : "{" + keys.length + "}"),
    ),
  );
  let offset = 0;
  const more = button(t("Ще 100", "Next 100"), () => load());
  function load() {
    more.remove();
    for (const k of keys.slice(offset, offset + 100))
      details.append(tree(k, value[k]));
    offset += 100;
    if (offset < keys.length) details.append(more);
  }
  details.ontoggle = () => {
    if (details.open && !offset) load();
  };
  return details;
}
export async function json(v) {
  const raw = (await run("Text", { path: v.file })).text;
  const root = tree(name(v.file), JSON.parse(raw.replace(/^\uFEFF/, "")));
  root.open = true;
  v.set(box("wb-tree", root));
}
export async function hex(v, offset = 0) {
  const id = (v.hexRequest = (v.hexRequest || 0) + 1);
  const { bytes, size } = await run("Hex", { path: v.file, offset });
  if (!v.live() || id !== v.hexRequest) return;
  const h = (n, width = 2) => n.toString(16).toUpperCase().padStart(width, "0");
  const lines = [];
  for (let i = 0; i < bytes.length; i += 16) {
    const a = bytes.slice(i, i + 16);
    lines.push(
      h(i + offset, 8) +
        "   " +
        a
          .map((x) => h(x))
          .join(" ")
          .padEnd(48) +
        "  " +
        a
          .map((x) => (x >= 32 && x < 127 ? String.fromCharCode(x) : "."))
          .join(""),
    );
  }
  const address = field(h(offset, 8));
  address.ariaLabel = t(
    "Адреса у шістнадцятковій системі",
    "Hexadecimal offset",
  );
  const go = button(t("Перейти", "Go"), () => {
    const value = address.value.trim();
    const n = parseInt(value, 16);
    if (
      !/^(?:0x)?[0-9a-f]+$/i.test(value) ||
      !Number.isSafeInteger(n) ||
      n >= Number(size)
    )
      throw Error(t("Некоректна адреса", "Invalid offset"));
    return hex(v, n);
  });
  address.onkeydown = (e) => {
    if (e.key === "Enter") go.click();
  };
  v.set(
    row(
      pager(
        offset > 0 && (() => hex(v, Math.max(0, offset - 4096))),
        offset + 4096 < Number(size) && (() => hex(v, offset + 4096)),
        size + " B",
      ),
      "0x",
      address,
      go,
    ),
    pre(lines.join("\n")),
  );
}
export async function sqlite(v) {
  const path = v.file;
  const names = await run("Sqlite", { path, table: "", offset: 0 });
  if (!names.length) {
    v.set(hint("Немає таблиць", "No tables"));
    return;
  }
  const select = node(
    "select",
    "wb-input",
    ...names.map((n) => node("option", "", n)),
  );
  select.ariaLabel = t("Таблиця", "Table");
  const view = box("wb-stack");
  let token = 0;
  async function page(offset) {
    const id = ++token;
    const { cols, data } = await run("Sqlite", {
      path,
      table: select.value,
      offset,
    });
    if (id !== token) return;
    view.replaceChildren(
      pager(
        offset > 0 && (() => page(offset - 50)),
        data.length > 50 && (() => page(offset + 50)),
        data.length
          ? offset + 1 + " – " + (offset + Math.min(50, data.length))
          : "0",
      ),
      table(cols, data.slice(0, 50)),
    );
  }
  select.onchange = () => page(0).catch(fail);
  v.set(
    row(
      select,
      hint("Лише читання · до 64 колонок", "Read only · first 64 columns"),
    ),
    view,
  );
  await page(0);
}
export function consoleView(v) {
  const start = button(
    t("Запустити PowerShell", "Start PowerShell"),
    async () => {
      v.busy = true;
      try {
        await run("ConsoleStart", { path: v.folder });
      } finally {
        v.busy = false;
      }
      let stopped = false,
        timer;
      const output = pre("PowerShell  ·  " + v.folder + "\n");
      const input = field("", "PS >");
      input.ariaLabel = t("Команда PowerShell", "PowerShell command");
      input.maxLength = 8192;
      const history = [];
      let i = 0,
        sending = false;
      async function send() {
        const line = input.value;
        if (!line.trim() || sending || stopped) return;
        sending = true;
        try {
          await run("ConsoleInput", { line });
        } finally {
          sending = false;
        }
        if (stopped || !v.live()) return;
        output.append("PS > " + line + "\n");
        history.push(line);
        i = history.length;
        if (input.value === line) input.value = "";
        input.focus();
      }
      input.onkeydown = (e) => {
        if (e.key === "Enter" && !e.repeat && !e.isComposing)
          send().catch(fail);
        if (["ArrowUp", "ArrowDown"].includes(e.key)) {
          e.preventDefault();
          i = Math.min(
            history.length,
            Math.max(0, i + (e.key === "ArrowUp" ? -1 : 1)),
          );
          input.value = history[i] || "";
        }
      };
      const poll = async () => {
        try {
          const { ended, output: text } = await run("ConsolePoll");
          if (stopped) return;
          if (text) {
            output.textContent = (output.textContent + text).slice(-262144);
            output.scrollTop = output.scrollHeight;
          }
          if (ended) {
            await stop();
            return;
          }
          timer = setTimeout(poll, 220);
        } catch (e) {
          if (!stopped) fail(e);
        }
      };
      async function stop() {
        if (stopped) return;
        stopped = true;
        clearTimeout(timer);
        await run("ConsoleStop");
        if (v.live()) consoleView(v);
      }
      v.cleanup = stop;
      const submit = button("↵", send, "primary");
      submit.ariaLabel = submit.title = t("Виконати команду", "Run command");
      v.set(output, row(input, submit, button(t("Зупинити", "Stop"), stop)));
      input.focus();
      poll();
    },
    "primary",
  );
  v.set(
    hint(
      "Локальна сесія Windows PowerShell. Вводьте лише перевірені команди по одному рядку. Перехід до іншого інструмента завершує сесію.",
      "Local Windows PowerShell session. Run trusted single-line commands only. Switching tools closes the session.",
    ),
    row(start),
  );
}

// Manifest plugins use a closed set of read-only transformations; no eval or network access.
function validate(p) {
  if (
    p?.version !== 1 ||
    typeof p.name !== "string" ||
    !p.name.trim() ||
    p.name.length > 48 ||
    !["lines", "fields", "stats"].includes(p.view) ||
    !Array.isArray(p.keys) ||
    !p.keys.every((x) => typeof x === "string" && x.length < 100) ||
    p.keys.length > 32
  )
    throw Error("Invalid Viter plugin");
  return {
    version: 1,
    name: p.name,
    view: p.view,
    keys: p.keys,
    enabled: true,
  };
}
export async function plugins(v) {
  const key = "extensions.v1";
  const list = JSON.parse((await rpc({ Load: key })) || "[]");
  const persist = async () => {
    await rpc({ Save: [key, JSON.stringify(list)] });
    await plugins(v);
  };
  const cards = box("wb-stack");
  for (const [i, p] of list.entries()) {
    const launch = button(t("Запустити", "Run"), async () => {
      const text = (await run("Text", { path: v.file })).text;
      if (p.view === "lines")
        result.replaceChildren(
          pre(
            text
              .split("\n")
              .filter((s) => p.keys.some((k) => s.includes(k)))
              .join("\n") || "∅",
          ),
        );
      if (p.view === "fields") {
        const data = JSON.parse(text.replace(/^\uFEFF/, ""));
        result.replaceChildren(
          pre(
            JSON.stringify(
              Object.fromEntries(p.keys.map((k) => [k, data[k]])),
              null,
              2,
            ),
          ),
        );
      }
      if (p.view === "stats")
        result.replaceChildren(
          pre(
            [
              text.length + " chars",
              text.split("\n").length + " lines",
              ...p.keys.map((k) => k + " · " + (text.split(k).length - 1)),
            ].join("\n"),
          ),
        );
    });
    launch.disabled = !p.enabled || !v.file;
    cards.append(
      row(
        node("b", "", p.name),
        launch,
        button(
          p.enabled ? t("Вимкнути", "Disable") : t("Увімкнути", "Enable"),
          () => {
            p.enabled = !p.enabled;
            return persist();
          },
        ),
        button(t("Видалити", "Remove"), () => {
          list.splice(i, 1);
          return persist();
        }),
      ),
    );
  }
  const result = box("wb-detail");
  const add = async (p) => {
    if (list.length >= 32 || list.some((x) => x.name === p.name))
      throw Error(t("Ліміт або повтор назви", "Limit or duplicate name"));
    list.push(validate(p));
    await persist();
  };
  const install = button(
    t("Встановити з вибраного JSON", "Install selected JSON"),
    async () =>
      add(
        JSON.parse(
          (await run("Text", { path: v.file })).text.replace(/^\uFEFF/, ""),
        ),
      ),
  );
  install.disabled = !v.file;
  v.set(
    row(
      install,
      button("+ TODO", () =>
        add({
          version: 1,
          name: "TODO",
          view: "lines",
          keys: ["TODO", "FIXME"],
        }),
      ),
    ),
    hint(
      "Виберіть текстовий файл для запуску. Плагіни лише читають текст і не виконують код.",
      "Select a text file to run plugins. Plugins read text without executing code.",
    ),
    cards,
    result,
  );
}
