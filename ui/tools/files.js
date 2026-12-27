import {
  $,
  node,
  box,
  row,
  button,
  t,
  field,
  ctx,
  hint,
  pre,
  table,
  pager,
  rpc,
  flow,
  size,
  bridge,
  fail,
  diagnostic,
  name,
} from "./base.js";
import { compare } from "./conflicts.js";
const join = (p, s) => p.replace(/\\+$/, "") + "\\" + s;
function fileLabel(path) {
  if (!path) return "—";
  const file = name(path);
  const folder = path.slice(0, path.length - file.length);
  const label = box("wb-file-label", node("b", "", file));
  if (folder) label.append(node("small", "", folder));
  label.title = path;
  return label;
}
const get = (k) => rpc({ Load: k });
const set = (k, value) => rpc({ Save: [k, JSON.stringify(value)] });
export function select(items) {
  const el = node("select", "wb-input");
  for (const [value, label] of items) el.add(new Option(label, value));
  return el;
}
export function labeled(label, field) {
  return node("label", "flow-label", label, field);
}
function checked(label, flag = false) {
  const input = node("input", "");
  input.type = "checkbox";
  input.checked = flag;
  return [input, node("label", "wb-row", input, label)];
}
function summary(p) {
  const errors = p.steps.filter((s) => s.error);
  return pre(
    t("Виконано", "Completed") +
      " · " +
      (p.steps.length - errors.length) +
      " / " +
      p.steps.length +
      "\n" +
      errors.map((s) => s.source.name + " · " + diagnostic(s.error)).join("\n"),
  );
}
// A result belongs to the exact field values that produced it. Never show a
// delayed Apply button after a new request, an edit or a change of tool.
export function previewArea(v) {
  const result = box("wb-stack");
  let revision = 0;
  const clear = () => {
    revision++;
    result.replaceChildren();
  };
  const render = async (request) => {
    const id = ++revision;
    const current = () => id === revision && v.live();
    result.replaceChildren(hint("Перевірка…", "Checking…"));
    try {
      const view = await request(current);
      if (current()) result.replaceChildren(...(view ? [view] : []));
    } catch (e) {
      if (!current()) return;
      result.replaceChildren();
      fail(e);
    }
  };
  return { result, clear, render };
}

export function review(v, plan, extra = []) {
  const { steps, id, action } = plan;
  const out = box("wb-stack");
  if (!steps.length)
    return box("wb-stack", hint("Немає змін", "No changes"), ...extra);
  const skip = new Set();
  steps.forEach((s, i) => {
    if (s.error) skip.add(i);
  });
  const valid = steps.length - skip.size;
  const count = node("span", "wb-hint");
  count.setAttribute("role", "status");
  const all = node("input", "");
  all.type = "checkbox";
  all.disabled = !valid;
  all.ariaLabel = all.title = t(
    "Вибрати всі доступні зміни на всіх сторінках",
    "Select all available changes on every page",
  );
  function update() {
    const n = steps.length - skip.size;
    all.checked = n > 0 && n === valid;
    all.indeterminate = n > 0 && n < valid;
    count.textContent = t("Вибрано ", "Selected ") + n + " / " + steps.length;
    apply.disabled = n === 0;
  }
  const apply = button(
    t("Застосувати", "Apply"),
    async () => {
      if (skip.size === steps.length || v.busy) return;
      const pending = rpc({ Run: [id, [...skip]] });
      if (action === "copy") {
        const [outcome] = await Promise.all([
          pending.then(
            (report) => ({ report }),
            (error) => ({ error }),
          ),
          v.switch("queue"),
        ]);
        const status = $("#flow-result");
        if (outcome.report) {
          bridge();
          if (status) status.replaceChildren(summary(outcome.report));
        } else if (status || v.live()) fail(outcome.error);
      } else {
        v.busy = true;
        try {
          const p = await pending;
          out.replaceChildren(summary(p));
          bridge();
        } finally {
          v.busy = false;
        }
      }
    },
    "primary",
  );
  const pageSize = 100;
  const pages = box("wb-stack");
  let offset = 0;
  function page(start) {
    offset = start;
    const end = Math.min(start + pageSize, steps.length);
    const data = steps.slice(start, end).map((s, j) => {
      const i = start + j;
      const choice = node("input", "");
      choice.type = "checkbox";
      choice.ariaLabel = (s.source.name || s.source.path) + " → " + s.dest;
      choice.checked = !skip.has(i);
      choice.disabled = !!s.error;
      choice.onchange = () => {
        if (choice.checked) skip.delete(i);
        else skip.add(i);
        update();
      };
      return [
        choice,
        fileLabel(s.source.path),
        fileLabel(s.dest),
        diagnostic(s.error) || (s.conflict ? t("Нова назва", "New name") : "✓"),
      ];
    });
    const grid = table(
      [
        all,
        t("Джерело", "Source"),
        t("Призначення", "Destination"),
        t("Стан", "Status"),
      ],
      data,
    );
    pages.replaceChildren(grid);
    if (steps.length > pageSize)
      pages.prepend(
        pager(
          start > 0 && (() => page(start - pageSize)),
          end < steps.length && (() => page(end)),
          `${start + 1}–${end} / ${steps.length}`,
        ),
      );
    update();
  }
  all.onchange = () => {
    const selected = all.checked;
    skip.clear();
    steps.forEach((s, i) => {
      if (s.error || !selected) skip.add(i);
    });
    page(offset);
    all.focus();
  };
  page(0);
  const actions = row(apply, count);
  const conflicts = steps.flatMap((s,i) => s.conflict && !s.error ? [[i,s.source,s.dest]] : []);
  if (conflicts.length) actions.append(button(
    t("Порівняти конфлікти", "Compare conflicts") + " · " + conflicts.length,
    () => compare(id, conflicts, skip, selected => {
      skip.clear();
      for (const i of selected) skip.add(i);
      page(offset);
    })
  ));
  out.append(actions, ...extra, pages);
  return out;
}
export async function rename(v) {
  if (!v.paths.length) {
    v.set(hint("Виберіть файли та натисніть F2", "Select files and press F2"));
    return;
  }
  const template = field("{name}_{n:003}.{ext}"),
    pattern = field("", "^(IMG|DSC)_(.*)$"),
    replacement = field("", "$2"),
    start = field("1");
  start.type = "number";
  start.min = 0;
  start.max = 999999;
  start.required = true;
  const { result, clear, render } = previewArea(v);
  const preview = () =>
    render(async (current) => {
      if (!start.reportValidity()) return;
      const p = await flow("rename", {
        paths: v.paths,
        template: template.value,
        pattern: pattern.value,
        replacement: replacement.value,
        start: Number(start.value),
      });
      if (current()) return review(v, p);
    });
  for (const el of [template, pattern, replacement, start]) el.oninput = clear;
  v.set(
    row(
      labeled(t("Шаблон", "Template"), template),
      labeled(t("Почати з", "Start at"), start),
    ),
    hint(
      "{name} · {ext} · {n} · {n:003} · {date:yyyy-MM-dd}",
      "{name} · {ext} · {n} · {n:003} · {date:yyyy-MM-dd}",
    ),
    row(
      labeled(
        t(
          "Регулярний вираз для назви без розширення",
          "Regex for filename stem",
        ),
        pattern,
      ),
      labeled(t("Замінити на", "Replace with"), replacement),
    ),
    row(button(t("Попередній перегляд", "Preview"), preview)),
    result,
  );
  await preview();
}
export async function files(v) {
  const ops = select([
    ["copy", t("Копіювати", "Copy")],
    ["split", t("Розділити", "Split")],
    ["join", t("Об’єднати", "Join")],
    ["hard", t("Жорстке посилання", "Hard link")],
    ["symbolic", t("Символічне посилання", "Symbolic link")],
  ]);
  const { result, clear, render } = previewArea(v);
  const output = field(""),
    mb = field("100"),
    order = box("flow-order");
  ops.ariaLabel = t("Файлова операція", "File operation");
  output.required = mb.required = true;
  mb.type = "number";
  mb.min = 1;
  mb.max = 1048576;
  const amount = labeled("MiB", mb);
  const paths = [...v.paths];
  function orderList() {
    order.replaceChildren();
    paths.forEach((p, i) => {
      const up = button("↑", () => {
        [paths[i - 1], paths[i]] = [paths[i], paths[i - 1]];
        orderList();
        clear();
      });
      up.disabled = i === 0;
      up.ariaLabel = t("Вище", "Move up") + " · " + name(p);
      order.append(row(up, name(p)));
    });
  }
  function reset() {
    clear();
    const kind = ops.value;
    const first = paths[0] || "";
    const root = v.path.startsWith("@") ? v.folder : v.path;
    output.value = !paths.length
      ? ""
      : kind === "copy"
        ? ctx().other || root
        : kind === "join"
          ? join(root, name(first).replace(/\.part\d+$/i, "") + ".joined")
          : kind === "split"
            ? first + ".split"
            : first + ".link";
    amount.hidden = kind !== "split";
    order.hidden = kind !== "join";
    if (kind === "join") orderList();
  }
  ops.onchange = reset;
  output.oninput = mb.oninput = clear;
  reset();
  const preview = () =>
    render(async (current) => {
      if (!output.reportValidity()) return;
      const kind = ops.value,
        dest = output.value.trim();
      if (kind === "split" && !mb.reportValidity()) return;
      const files = await flow("entries", { paths });
      if (!current()) return;
      if (kind === "copy") {
        const plan = await rpc({
          Plan: ["copy", files, files.map((e) => join(dest, e.name))],
        });
        if (current()) return review(v, plan);
        return;
      }
      if (kind !== "join" && files.length !== 1)
        throw Error(t("Виберіть один елемент", "Select a single item"));
      const n = Number(mb.value) * 1048576;
      const opts = {
        paths: [...paths],
        dest,
        size: kind === "split" ? n : 0,
        version: files.map((e) => e.version),
      };
      const label =
        kind === "split"
          ? dest + ".part00001 … × " + Math.ceil(files[0].size / n)
          : dest;
      return box(
        "wb-stack",
        pre(files.map((e) => e.path).join("\n") + "\n→ " + label),
        row(
          button(
            t("Створити", "Create"),
            async () => {
              v.busy = true;
              try {
                const count = await flow(kind, opts);
                result.replaceChildren(pre("✓ " + label + " · " + count));
                bridge();
              } finally {
                v.busy = false;
              }
            },
            "primary",
          ),
        ),
      );
    });
  const previewButton = button(t("Перевірити", "Preview"), preview, "primary");
  previewButton.disabled = !paths.length;
  v.set(
    row(
      ops,
      amount,
      button(t("Перейменувати", "Rename"), () => v.switch("rename")),
    ),
    hint(
      "Для копіювання вкажіть папку, для інших дій — повний шлях до нового файла. Для символічних посилань може знадобитися режим розробника Windows.",
      "Use a destination folder for copies or a new full filename for other operations. Symbolic links may require Windows Developer Mode.",
    ),
    labeled(t("Призначення", "Destination"), output),
    order,
    row(
      previewButton,
      paths.length
        ? paths.length + t(" вибрано", " selected")
        : t(
            "Спочатку виберіть файли або папки",
            "Select files or folders first",
          ),
      button(t("Скасувати операцію", "Undo operation"), () =>
        render(async (current) => {
          const plan = await rpc("Undo");
          if (current()) return review(v, plan);
        }),
      ),
    ),
    result,
  );
}
export function sync(v) {
  const source = field(v.folder),
    target = field(ctx().other || ""),
    [both, label] = checked(t("В обидва боки", "Both directions")),
    { result, clear, render } = previewArea(v);
  source.required = target.required = true;
  const valid = () => source.reportValidity() && target.reportValidity();
  for (const x of [source, target, both]) x.oninput = clear;
  v.set(
    labeled(t("Джерело", "Source"), source),
    labeled(t("Призначення", "Destination"), target),
    label,
    hint(
      "Синхронізація додає відсутні файли. Конфлікти залишаються без змін. Видалення не виконуються.",
      "Sync adds missing files. Conflicts are left unchanged. No deletions.",
    ),
    row(
      button(t("Порівняти", "Compare"), () =>
        render(async () => {
          if (valid())
            return pre(await rpc({ Compare: [source.value, target.value] }));
        }),
      ),
      button(
        t("План синхронізації", "Preview sync"),
        () =>
          render(async (current) => {
            if (!valid()) return;
            const data = await flow("sync", {
              paths: [source.value],
              dest: target.value,
              both: both.checked,
            });
            if (current()) {
              const extras = [];
              if (Array.isArray(data.diff) && data.diff.length) {
                const counts = {
                  "only-left": 0,
                  "only-right": 0,
                  diff: 0,
                  "same-date": 0,
                };
                for (const d of data.diff)
                  if (counts[d.state] !== undefined) counts[d.state]++;
                const badges = row(
                  node("span", "wb-hint", "← " + t("Лише в джерелі: ", "Source only: ") + counts["only-left"]),
                  node("span", "wb-hint", "→ " + t("Лише в призначенні: ", "Target only: ") + counts["only-right"]),
                  node("span", "wb-hint", "≠ " + t("Відмінності: ", "Modified: ") + counts.diff),
                  ...(counts["same-date"]
                    ? [node("span", "wb-hint", "= " + t("Різна дата: ", "Date differs: ") + counts["same-date"])]
                    : []),
                );
                const diffRows = data.diff.slice(0, 200).map((d) => [
                  d.state === "only-left"
                    ? "←"
                    : d.state === "only-right"
                      ? "→"
                      : d.state === "diff"
                        ? "≠"
                        : "= date",
                  d.rel,
                  d.src_size == null ? "—" : size(d.src_size),
                  d.dst_size == null ? "—" : size(d.dst_size),
                ]);
                extras.push(
                  box(
                    "sync-diff",
                    badges,
                    node(
                      "details",
                      "",
                      node("summary", "", t("Таблиця різниці файлів", "File difference table") + " (" + data.diff.length + ")"),
                      table([t("Стан", "State"), t("Шлях", "Path"), t("Джерело", "Source"), t("Ціль", "Target")], diffRows),
                    ),
                  ),
                );
              } else if (data.conflicts.length) {
                extras.push(
                  pre(
                    t("Конфлікти", "Conflicts") +
                      "\n" +
                      data.conflicts.join("\n"),
                  ),
                );
              }
              return review(v, data.plan, extras);
            }
          }),
        "primary",
      ),
    ),
    result,
  );
}
export async function history(v) {
  const { result, render } = previewArea(v);
  const show = (dest) =>
    render(async (current) => {
      const data = await flow("history", { dest });
      if (current())
        return data.length
          ? table(
              [
                t("Коли", "When"),
                t("Дія", "Action"),
                t("Джерело", "Source"),
                t("Призначення", "Destination"),
                t("Стан", "Status"),
              ],
              data,
            )
          : hint("Записів немає", "No records");
    });
  v.set(
    row(
      button(t("Усі дії", "All actions"), () => show("")),
      ...(v.paths.length
        ? [button(name(v.paths[0]), () => show(v.paths[0]))]
        : []),
    ),
    hint(
      "Останні 500 операцій Viter. Ctrl+Z пропонує повернути останнє переміщення, перейменування або незмінені копії файлів. Копії переносяться у Viter Undo.",
      "Last 500 Viter actions. Ctrl+Z previews undo for the last move, rename or unchanged file copies. Copies go to Viter Undo.",
    ),
    result,
  );
  await show(v.paths[0] || "");
}
export async function queue(v) {
  const graph = node("canvas", "wb-chart");
  graph.width = 900;
  graph.height = 100;
  const c = graph.getContext("2d"),
    samples = [],
    rate = node("b", ""),
    status = box("wb-hint"),
    jobs = box("wb-stack"),
    result = box("");
  result.id = "flow-result";
  const meter = node("progress", "flow-progress");
  meter.ariaLabel = t("Копіювання", "Copy progress");
  const limit = field("0");
  limit.type = "number";
  limit.ariaLabel = t("Обмеження швидкості, МіБ/с", "Speed limit, MiB/s");
  limit.required = true;
  limit.min = 0;
  limit.max = 102400;
  limit.step = "any";
  const pause = button("", () => flow(paused ? "play" : "pause")),
    stop = button(t("Перервати", "Interrupt"), () => flow("stop"));
  const limitButton = button(t("Задати ліміт", "Set limit"), async () => {
    if (limit.reportValidity())
      await flow("limit", { rate: Math.round(Number(limit.value) * 1048576) });
  });
  let paused = false,
    last = null,
    timer,
    previous = "",
    stamp = 0;
  const refresh = async () => {
    try {
      const q = await flow("queue");
      if (!v.live()) return;
      if (last === null) limit.value = String(q.limit / 1048576);
      const now = performance.now();
      const speed =
        last === null
          ? 0
          : ((q.bytes - last) * 1000) / Math.max(1, now - stamp);
      stamp = now;
      last = q.bytes;
      rate.textContent = size(Math.max(0, speed)) + t("/с", "/s");
      samples.push(speed);
      if (samples.length > 90) samples.shift();
      c.clearRect(0, 0, 900, 100);
      c.beginPath();
      c.moveTo(0, 98);
      const peak = Math.max(1, ...samples);
      samples.forEach((s, i) => c.lineTo((i + 1) * 10, 98 - (s / peak) * 95));
      c.lineWidth = 3;
      c.strokeStyle = "#4188ec";
      c.stroke();
      c.lineTo(samples.length * 10, 100);
      c.lineTo(0, 100);
      c.fillStyle = "#4188ec28";
      c.fill();
      paused = q.paused;
      pause.textContent = paused
        ? t("Продовжити", "Resume")
        : t("Пауза", "Pause");
      stop.disabled = pause.disabled = !q.active;
      meter.max = q.total || 1;
      meter.value = q.active ? q.current : 0;
      status.textContent = q.active
        ? (paused ? t("Пауза · ", "Paused · ") : "") +
          size(q.current) +
          " / " +
          size(q.total)
        : t("Активних передач немає", "No active transfers");
      const key = JSON.stringify([q.active, q.jobs]);
      if (previous !== key) {
        previous = key;
        jobs.replaceChildren(
          ...q.jobs.map(([id, label, dest, error, temp]) => {
            const card = box(
              "wb-card",
              row(node("b", "", (id === q.active ? "● " : "") + label)),
              box("wb-hint", dest),
            );
            if (error) card.append(pre(diagnostic(error) + "\n" + temp));
            if (!q.active)
              card.append(
                row(
                  button(t("Відновити", "Resume"), async () => {
                    const report = await flow("retry", { id });
                    result.replaceChildren(summary(report));
                    bridge();
                  }),
                  button(t("Прибрати з черги", "Forget job"), async () => {
                    if (
                      confirm(
                        t(
                          "Прибрати завдання? Часткові дані залишаться на диску.",
                          "Forget task? Partial data will remain on disk.",
                        ),
                      )
                    )
                      await flow("forget", { id });
                  }),
                ),
              );
            return card;
          }),
        );
      }
      timer = setTimeout(refresh, q.active ? 450 : 1200);
    } catch (e) {
      if (v.live()) {
        fail(e);
        timer = setTimeout(refresh, 3000);
      }
    }
  };
  v.cleanup = () => {
    clearTimeout(timer);
    $("#refresh-queue")?.dispatchEvent(new Event("change",{bubbles:true}));
  };
  v.set(
    row(rate, status),
    graph,
    meter,
    row(pause, stop, limit, "MiB/s", limitButton),
    hint(
      "0 — без обмеження. Після переривання відновіть завдання зі списку.",
      "0 means unlimited. Resume interrupted jobs from the list.",
    ),
    jobs,
    result,
  );
  await refresh();
}

const ruleKey = "sorting.rules.v1";
let seen = new Map(),
  checking = false;
function canSort() {
  return (
    ctx().private !== "true" &&
    ctx().running !== "true" &&
    !$("dialog[open]") &&
    !$(".planner")
  );
}
async function tick() {
  if (checking || !canSort()) return;
  checking = true;
  try {
    const saved = JSON.parse((await get(ruleKey)) || "null");
    if (!saved?.enabled || !canSort()) return;
    const proposals = await flow("rules", saved);
    const ready = proposals.filter(
      (p) => seen.get(p.entry.path) === p.entry.version,
    );
    seen = new Map(proposals.map((p) => [p.entry.path, p.entry.version]));
    if (!ready.length || !canSort()) return;
    for (const kind of ["move", "copy"]) {
      const group = ready.filter((a) => (a.action || "move") === kind);
      if (!group.length || !canSort()) continue;
      const p = await rpc({
        Plan: [kind, group.map((a) => a.entry), group.map((a) => a.dest)],
      });
      const skip = p.steps.flatMap((s, i) => (s.error || s.conflict ? [i] : []));
      if (skip.length !== group.length && canSort()) {
        await rpc({ Run: [p.id, skip] });
        const skipSet = new Set(skip);
        for (let i = 0; i < group.length; i++) {
          const item = group[i];
          if (!skipSet.has(i) && item.tags) {
            const targetEntry = { ...item.entry, path: item.dest };
            await rpc({ Tags: [[targetEntry], item.tags] }).catch(() => {});
          }
        }
      }
    }
  } catch (e) {
    console.warn("Viter sorting unavailable");
  } finally {
    checking = false;
  }
}
export function monitor() {
  setInterval(tick, 30000);
}
export async function rules(v) {
  let saved = JSON.parse((await get(ruleKey)) || "null");
  const dir = field(saved?.dest || (await flow("downloads")));
  const [enabled, label] = checked(
    t(
      "Автоматично переміщувати стабільні файли кожні 30 с",
      "Automatically move stable files every 30 s",
    ),
    saved?.enabled,
  );
  const list = box("wb-stack"),
    { result, clear, render } = previewArea(v);
  dir.oninput = enabled.oninput = list.oninput = clear;
  const add = (r = {}) => {
    clear();
    const enabledRule = node("input", "");
    enabledRule.type = "checkbox";
    enabledRule.checked = r.enabled !== false;
    enabledRule.ariaLabel = t("Увімкнути правило", "Enable rule");
    const types = field(r.extensions || "", "png,jpg");
    types.ariaLabel = t(
      "Розширення через кому",
      "Extensions separated by commas",
    );
    const dest = field(r.folder || "", t("Підпапка", "Subfolder"));
    dest.ariaLabel = dest.placeholder;
    const remove = button("×", () => {
      item.remove();
      clear();
    });
    remove.ariaLabel = remove.title = t("Прибрати правило", "Remove rule");
    const namePat = field(r.name_pattern || "", t("Шаблон імені або regex", "Name pattern or regex"));
    const [useRegex, regexLabel] = checked("Regex", !!r.use_regex);
    const kindSel = select([
      ["", t("Будь-який тип", "Any type")],
      ["image", t("Зображення", "Images")],
      ["document", t("Документи", "Documents")],
      ["video", t("Відео", "Video")],
      ["audio", t("Аудіо", "Audio")],
      ["archive", t("Архіви", "Archives")],
      ["code", t("Код", "Code")],
    ]);
    kindSel.value = r.kind || "";
    const minMb = field(r.min_mb ?? "", t("Мін. МБ", "Min MB"));
    minMb.type = "number";
    minMb.min = 0;
    minMb.step = "any";
    const maxMb = field(r.max_mb ?? "", t("Макс. МБ", "Max MB"));
    maxMb.type = "number";
    maxMb.min = 0;
    maxMb.step = "any";
    const minAge = field(r.min_age_days ?? "", t("Вік, дні", "Age, days"));
    minAge.type = "number";
    minAge.min = 0;
    minAge.step = 1;
    const subBy = select([
      ["", t("Без підпапки", "No subfolder")],
      ["month", t("За місяцем (YYYY-MM)", "By month (YYYY-MM)")],
      ["year", t("За роком (YYYY)", "By year (YYYY)")],
      ["ext", t("За розширенням", "By extension")],
    ]);
    subBy.value = r.subfolder_by || "";
    const actSel = select([
      ["move", t("Перемістити", "Move")],
      ["copy", t("Копіювати", "Copy")],
    ]);
    actSel.value = r.action === "copy" ? "copy" : "move";
    const autoTags = field(r.tags || "", t("Авто-теги (через кому)", "Auto-tags (comma-separated)"));
    const adv = node(
      "details",
      "wb-rule-adv",
      node("summary", "", t("Розширені умови", "Advanced conditions")),
      row(kindSel, namePat, regexLabel),
      row(minMb, maxMb, minAge),
      row(subBy, actSel, autoTags),
    );
    const hasAdv = !!(r.name_pattern || r.kind || r.min_mb != null || r.max_mb != null || r.min_age_days != null || r.subfolder_by || r.tags || r.action === "copy");
    if (hasAdv) adv.open = true;
    const item = box("wb-rule-card", row(enabledRule, types, dest, remove), adv);
    item._fields = { enabledRule, types, dest, namePat, useRegex, kindSel, minMb, maxMb, minAge, subBy, actSel, autoTags };
    list.append(item);
  };
  for (const r of saved?.rule || [
    { extensions: "png,jpg,jpeg,webp", folder: t("Зображення", "Images") },
    { extensions: "pdf,docx,txt", folder: t("Документи", "Documents") },
  ])
    add(r);
  const optNum = (el) => (el.value.trim() === "" ? null : Number(el.value));
  const config = () => ({
    dest: dir.value,
    enabled: enabled.checked,
    rule: [...list.children].map((el) => {
      const f = el._fields;
      return {
        enabled: f.enabledRule.checked,
        extensions: f.types.value,
        folder: f.dest.value,
        name_pattern: f.namePat.value,
        use_regex: f.useRegex.checked,
        kind: f.kindSel.value,
        min_mb: optNum(f.minMb),
        max_mb: optNum(f.maxMb),
        min_age_days: optNum(f.minAge),
        subfolder_by: f.subBy.value,
        action: f.actSel.value,
        tags: f.autoTags.value,
      };
    }),
  });
  const preview = () =>
    render(async (current) => {
      const opts = config();
      const matches = await flow("rules", opts);
      if (!current()) return;
      return box(
        "wb-stack",
        row(
          button(
            t("Зберегти правила", "Save rules"),
            async () => {
              if (JSON.stringify(config()) !== JSON.stringify(opts))
                throw Error(t("Повторіть перевірку", "Preview again"));
              if (
                opts.enabled &&
                !confirm(
                  t(
                    "Правила застосовуватимуться також до наявних файлів у цій папці. Увімкнути?",
                    "Rules also affect existing files here. Enable?",
                  ),
                )
              )
                return;
              await set(ruleKey, opts);
              saved = opts;
              seen.clear();
              result.replaceChildren(pre("✓ " + opts.dest));
            },
            "primary",
          ),
          matches.length > 200
            ? t("Перші 200 з ", "First 200 of ") + matches.length
            : String(matches.length),
        ),
        table(
          [t("Дія", "Action"), t("Файл", "File"), t("Куди", "Destination"), t("Теги", "Tags")],
          matches.slice(0, 200).map((p) => [
            p.action === "copy" ? t("Копія", "Copy") : t("Переміщ.", "Move"),
            p.entry.name,
            p.dest,
            p.tags || "—",
          ]),
        ),
      );
    });
  v.set(
    labeled(t("Папка для сортування", "Folder to sort"), dir),
    label,
    hint(
      "Перше відповідне правило переміщує файл у підпапку після двох однакових перевірок. Зайняті імена пропускаються. Працює у відкритому Viter.",
      "First matching rule wins after two stable checks. Occupied destinations are skipped. Runs while Viter is open.",
    ),
    list,
    row(
      button(t("+ Правило", "+ Rule"), () => add()),
      button(t("Перевірити правила", "Preview rules"), preview, "primary"),
      button(t("Вимкнути всі", "Disable all"), async () => {
        clear();
        await set(ruleKey, { ...(saved || config()), enabled: false });
        enabled.checked = false;
        seen.clear();
        result.replaceChildren(pre("✓ OFF"));
      }),
    ),
    result,
  );
}
