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
  rpc,
  flow,
  size,
  bridge,
  fail,
  name,
} from "./base.js";
const join = (p, s) => p.replace(/\\+$/, "") + "\\" + s;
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
      errors.map((s) => s.source.name + " · " + s.error).join("\n"),
  );
}
export function review(v, plan, extra = []) {
  const { steps, id, action } = plan;
  const out = box("wb-stack");
  if (!steps.length)
    return box("wb-stack", hint("Немає змін", "No changes"), ...extra);
  const skip = new Set();
  const apply = button(
    t("Застосувати", "Apply"),
    async () => {
      if (skip.size === steps.length) return;
      const pending = rpc({ Run: [id, [...skip]] });
      if (action === "copy") {
        await v.switch("queue");
        pending
          .then((p) => {
            bridge();
            const status = $("#flow-result");
            if (status) status.replaceChildren(summary(p));
          })
          .catch(fail);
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
  const data = steps.map((s, i) => {
    const [choice] = checked("", !s.error);
    if (s.error) {
      skip.add(i);
      choice.disabled = true;
    }
    choice.onchange = () => {
      if (choice.checked) skip.delete(i);
      else skip.add(i);
      apply.disabled = skip.size === steps.length;
    };
    return [
      choice,
      s.source.path || "—",
      s.dest,
      s.error || (s.conflict ? t("Нова назва", "New name") : "✓"),
    ];
  });
  apply.disabled = skip.size === steps.length;
  out.append(
    row(apply, t("Перевірте зміни", "Review changes") + " · " + steps.length),
    ...extra,
    table(
      [
        "",
        t("Джерело", "Source"),
        t("Призначення", "Destination"),
        t("Стан", "Status"),
      ],
      data,
    ),
  );
  return out;
}
export async function rename(v) {
  const template = field("{name}_{n:003}.{ext}"),
    pattern = field("", "^(IMG|DSC)_(.*)$"),
    replacement = field("", "$2"),
    start = field("1");
  start.type = "number";
  start.min = 0;
  start.max = 999999;
  const result = box("wb-stack");
  const preview = async () => {
    result.replaceChildren();
    const p = await flow("rename", {
      paths: v.paths,
      template: template.value,
      pattern: pattern.value,
      replacement: replacement.value,
      start: Number(start.value),
    });
    result.replaceChildren(review(v, p));
  };
  for (const el of [template, pattern, replacement, start])
    el.oninput = () => result.replaceChildren();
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
    row(button(t("Попередній перегляд", "Preview"), preview, "primary")),
    result,
  );
  if (v.paths.length) await preview();
  else
    result.append(
      hint("Виберіть файли та натисніть F2", "Select files and press F2"),
    );
}
export async function files(v) {
  const ops = select([
    ["copy", t("Копіювати", "Copy")],
    ["split", t("Розділити", "Split")],
    ["join", t("Об’єднати", "Join")],
    ["hard", t("Жорстке посилання", "Hard link")],
    ["symbolic", t("Символічне посилання", "Symbolic link")],
  ]);
  const output = field(""),
    mb = field("100"),
    result = box("wb-stack"),
    order = box("flow-order");
  mb.type = "number";
  mb.min = 1;
  mb.max = 1048576;
  const amount = labeled("MiB", mb);
  let paths = [...v.paths];
  function orderList() {
    order.replaceChildren();
    paths.forEach((p, i) => {
      const up = button("↑", () => {
        [paths[i - 1], paths[i]] = [paths[i], paths[i - 1]];
        orderList();
        result.replaceChildren();
      });
      up.disabled = i === 0;
      order.append(row(up, name(p)));
    });
  }
  function reset() {
    result.replaceChildren();
    const kind = ops.value;
    const first = paths[0] || "";
    output.value =
      kind === "copy"
        ? ctx().other || v.path
        : kind === "join"
          ? join(v.path, name(first).replace(/\.part\d+$/i, "") + ".joined")
          : kind === "split"
            ? first + ".split"
            : first + ".link";
    amount.hidden = kind !== "split";
    order.hidden = kind !== "join";
    if (kind === "join") orderList();
  }
  ops.onchange = reset;
  output.oninput = mb.oninput = () => result.replaceChildren();
  reset();
  async function preview() {
    result.replaceChildren();
    const kind = ops.value,
      dest = output.value.trim(),
      files = await flow("entries", { paths });
    if (kind === "copy") {
      const plan = await rpc({
        Plan: ["copy", files, files.map((e) => join(dest, e.name))],
      });
      result.append(review(v, plan));
      return;
    }
    if (kind !== "join" && files.length !== 1)
      throw Error(t("Виберіть один елемент", "Select a single item"));
    const n = Number(mb.value) * 1048576;
    if (kind === "split" && (!n || !mb.checkValidity())) {
      mb.reportValidity();
      return;
    }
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
    result.append(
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
  }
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
      button(t("Перевірити", "Preview"), preview, "primary"),
      paths.length + t(" вибрано", " selected"),
      button(
        t("Скасувати операцію", "Undo operation") + " · Ctrl+Z",
        async () => result.replaceChildren(review(v, await rpc("Undo"))),
      ),
    ),
    result,
  );
}
export function sync(v) {
  const source = field(v.folder),
    target = field(ctx().other || ""),
    [both, label] = checked(t("В обидва боки", "Both directions")),
    result = box("wb-stack");
  for (const x of [source, target, both])
    x.oninput = () => result.replaceChildren();
  v.set(
    labeled(t("Джерело", "Source"), source),
    labeled(t("Призначення", "Destination"), target),
    label,
    hint(
      "Синхронізація додає відсутні файли. Конфлікти залишаються без змін. Видалення не виконуються.",
      "Sync adds missing files. Conflicts are left unchanged. No deletions.",
    ),
    row(
      button(t("Порівняти", "Compare"), async () =>
        result.replaceChildren(
          pre(await rpc({ Compare: [source.value, target.value] })),
        ),
      ),
      button(
        t("План синхронізації", "Preview sync"),
        async () => {
          const data = await flow("sync", {
            paths: [source.value],
            dest: target.value,
            both: both.checked,
          });
          result.replaceChildren(
            review(
              v,
              data.plan,
              data.conflicts.length
                ? [
                    pre(
                      t("Конфлікти", "Conflicts") +
                        "\n" +
                        data.conflicts.join("\n"),
                    ),
                  ]
                : [],
            ),
          );
        },
        "primary",
      ),
    ),
    result,
  );
}
export async function history(v) {
  const result = box("wb-stack");
  async function show(dest) {
    const data = await flow("history", { dest });
    result.replaceChildren(
      data.length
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
        : hint("Записів немає", "No records"),
    );
  }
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
  const limit = field("0");
  limit.type = "number";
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
      rate.textContent = size(Math.max(0, speed)) + "/s";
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
      meter.value = q.current;
      status.textContent = q.active
        ? size(q.current) + " / " + size(q.total)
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
            if (error) card.append(pre(error + "\n" + temp));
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
      if (v.live()) fail(e);
    }
  };
  v.cleanup = () => clearTimeout(timer);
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
async function tick() {
  if (
    checking ||
    ctx().private === "true" ||
    ctx().running === "true" ||
    $("dialog[open]") ||
    $(".planner")
  )
    return;
  checking = true;
  try {
    const saved = JSON.parse((await get(ruleKey)) || "null");
    if (!saved?.enabled) return;
    const proposals = await flow("rules", saved);
    const ready = proposals.filter(
      (p) => seen.get(p.entry.path) === p.entry.version,
    );
    seen = new Map(proposals.map((p) => [p.entry.path, p.entry.version]));
    if (!ready.length || $("dialog[open]") || $(".planner")) return;
    const p = await rpc({
      Plan: ["move", ready.map((a) => a.entry), ready.map((a) => a.dest)],
    });
    const skip = p.steps.flatMap((s, i) => (s.error || s.conflict ? [i] : []));
    if (skip.length !== ready.length) await rpc({ Run: [p.id, skip] });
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
  const saved = JSON.parse((await get(ruleKey)) || "null");
  const dir = field(saved?.dest || (await flow("downloads")));
  const [enabled, label] = checked(
    t(
      "Автоматично переміщувати стабільні файли кожні 30 с",
      "Automatically move stable files every 30 s",
    ),
    saved?.enabled,
  );
  const list = box("wb-stack"),
    result = box("wb-stack");
  const add = (extensions = "", folder = "") => {
    const item = row(
      field(extensions, "png,jpg"),
      field(folder, t("Підпапка", "Subfolder")),
      button("×", () => item.remove()),
    );
    list.append(item);
  };
  for (const r of saved?.rule || [
    { extensions: "png,jpg,jpeg,webp", folder: t("Зображення", "Images") },
    { extensions: "pdf,docx,txt", folder: t("Документи", "Documents") },
  ])
    add(r.extensions, r.folder);
  const config = () => ({
    dest: dir.value,
    enabled: enabled.checked,
    rule: [...list.children].map((el) => ({
      extensions: el.children[0].value,
      folder: el.children[1].value,
    })),
  });
  async function preview() {
    const opts = config();
    const matches = await flow("rules", opts);
    result.replaceChildren(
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
            seen.clear();
            result.replaceChildren(pre("✓ " + opts.dest));
          },
          "primary",
        ),
        String(matches.length),
      ),
      table(
        [t("Файл", "File"), t("Куди", "Destination")],
        matches.slice(0, 200).map((p) => [p.entry.name, p.dest]),
      ),
    );
  }
  v.set(
    dir,
    label,
    hint(
      "Перше відповідне правило переміщує файл у підпапку після двох однакових перевірок. Зайняті імена пропускаються. Працює у відкритому Viter.",
      "First matching rule wins after two stable checks. Occupied destinations are skipped. Runs while Viter is open.",
    ),
    list,
    row(
      button("+", () => add()),
      button(t("Перевірити правила", "Preview rules"), preview),
      button(t("Вимкнути всі", "Disable all"), async () => {
        await set(ruleKey, { ...(saved || config()), enabled: false });
        enabled.checked = false;
        seen.clear();
        result.replaceChildren(pre("✓ OFF"));
      }),
    ),
    result,
  );
}
