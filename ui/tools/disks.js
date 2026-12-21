import {
  node,
  box,
  button,
  t,
  name,
  row,
  hint,
  run,
  table,
  field,
  folderSizes,
  size,
  ctx,
  rpc,
} from "./base.js";
const colors = [
  "#347dd2",
  "#168273",
  "#6059c5",
  "#bc6443",
  "#38659b",
  "#ac5084",
  "#337789",
];
let history = [],
  last = null,
  days = 180;
const warned = new Set();
export async function sample() {
  if (!ctx().path) return;
  history = await run("History", { private: ctx().private === "true" });
  for (const d of history) {
    if (d.free / d.total >= 0.1) {
      warned.delete(d.root);
      continue;
    }
    if (warned.has(d.root)) continue;
    warned.add(d.root);
    const msg = box(
      "wb-warning",
      t("Мало місця · ", "Low space · ") +
        d.root +
        " · " +
        size(d.free) +
        t(" вільно", " free") +
        " (" +
        Math.floor((d.free / d.total) * 100) +
        "%)",
      button("×", () => msg.remove()),
    );
    msg.setAttribute("role", "alert");
    msg.querySelector("button").ariaLabel = t("Закрити", "Dismiss");
    document.querySelector("#disk-alerts").append(msg);
    setTimeout(() => msg.remove(), 8000);
  }
}
function metric(label, value) {
  return box("wb-stat", node("small", "", label), node("strong", "", value));
}
function chart(series) {
  const el = node("canvas", "wb-chart");
  el.width = 1000;
  el.height = 130;
  const c = el.getContext("2d");
  const values = series.map((x) => x[1]),
    max = Math.max(...values),
    min = Math.min(...values);
  const first = series[0][0],
    span = series.at(-1)[0] - first;
  const coords = series.map(([t, v]) => [
    6 + ((t - first) / Math.max(1, span)) * 988,
    118 - ((v - min) / Math.max(1, max - min)) * 109,
  ]);
  c.strokeStyle = "#5497f3";
  c.lineWidth = 3;
  c.beginPath();
  for (const [x, y] of coords) c.lineTo(x, y);
  c.stroke();
  for (const [x, y] of coords) {
    c.fillStyle = "#5497f3";
    c.beginPath();
    c.arc(x, y, 3, 0, Math.PI * 2);
    c.fill();
  }
  const desc = box("wb-hint");
  function show([ts, n]) {
    desc.textContent =
      new Date(ts * 1000).toLocaleString() +
      "  ·  " +
      size(n) +
      t(" вільно", " free");
  }
  show(series.at(-1));
  el.onmousemove = (e) => {
    const x = (e.offsetX / el.clientWidth) * 1000;
    let best = 0;
    coords.forEach(([px], i) => {
      if (Math.abs(px - x) < Math.abs(coords[best][0] - x)) best = i;
    });
    show(series[best]);
  };
  return box("", el, desc);
}
export async function drives(v) {
  await sample();
  const cards = box("wb-stack");
  for (const d of history) {
    const used = 1 - d.free / d.total;
    const fill = box("wb-fill");
    fill.style.width = used * 100 + "%";
    if (used > 0.9) fill.style.background = "var(--danger)";
    cards.append(
      box(
        "wb-card",
        row(
          node("strong", "", d.root),
          size(d.free) + " / " + size(d.total) + t(" вільно", " free"),
          button(t("Аналізувати", "Analyze"), () => v.switch("scan", d.root)),
        ),
        box("wb-meter", fill),
        chart(d.series),
      ),
    );
  }
  v.set(
    hint(
      "Вільне місце · погодинно за 90 днів, доки працює Viter. У приватному режимі історія не записується. Попередження при залишку менше 10%.",
      "Free space · hourly for 90 days while Viter is running. No private history. Alerts below 10%.",
    ),
    cards,
  );
}
export async function smart(v) {
  const data = await run("Smart");
  const cards = data.drives.map((d) =>
    box(
      "wb-card",
      row(
        node("strong", "", d.name),
        d.type + " · " + d.bus,
        size(d.size),
        node("b", d.health === "Healthy" ? "plus" : "minus", d.health),
      ),
      row(
        ...[
          [t("Температура", "Temperature"), d.temp, " °C"],
          [t("Знос", "Wear"), d.wear, "%"],
          [t("Напрацювання", "Power on"), d.hours, t(" год", " h")],
          ...(d.spare == null
            ? [
                [t("Помилки читання", "Read errors"), d.readErrors, ""],
                [t("Помилки запису", "Write errors"), d.writeErrors, ""],
              ]
            : [
                [t("Резерв", "Spare"), d.spare, "%"],
                [t("Помилки носія", "Media errors"), d.mediaErrors, ""],
              ]),
        ].map(([label, val, unit]) =>
          metric(label, val == null ? "—" : val + unit),
        ),
      ),
    ),
  );
  v.set(
    ...cards,
    hint(
      "Лічильники Windows Storage. Риска означає, що драйвер не надав даних.",
      "Windows Storage counters. A dash indicates unavailable data.",
    ),
    data.predict.length
      ? table(
          ["SMART", t("Прогноз відмови", "Failure predicted"), "Code"],
          data.predict.map((p) => [
            p.InstanceName,
            String(p.PredictFailure),
            p.Reason,
          ]),
        )
      : hint(
          "Прогноз SMART недоступний для поточного драйвера або облікового запису.",
          "SMART prediction unavailable for this driver or account.",
        ),
  );
}
function treemap(data, v) {
  const map = box("wb-map");
  const tiles = data.tiles
    .filter(([n]) => n > 0)
    .map(([n, p]) => ({
      n,
      p,
      dir:
        Object.hasOwn(data.sizes, p) || data.folders.some(([, s]) => s === p),
    }));
  const rest = data.total - tiles.reduce((s, x) => s + x.n, 0);
  if (rest > 0) tiles.push({ n: rest, p: t("Решта", "Other"), other: true });
  function split(items, x, y, w, h) {
    if (!items.length) return;
    if (items.length === 1) {
      const { n, p, dir, other } = items[0];
      const b = other
        ? box("wb-tile")
        : button(
            "",
            () => (dir ? v.switch("scan", p) : rpc({ Properties: p })),
            "wb-tile",
          );
      b.title = p + " · " + size(n);
      b.ariaLabel = b.title;
      const i = tiles.indexOf(items[0]);
      Object.assign(b.style, {
        left: x + "%",
        top: y + "%",
        width: w + "%",
        height: h + "%",
        background: colors[i % colors.length],
      });
      if (w > 6 && h > 7)
        b.append(node("strong", "", name(p)), node("small", "", size(n)));
      map.append(b);
      return;
    }
    const sum = items.reduce((s, a) => s + a.n, 0);
    let a = items[0].n,
      k = 1;
    while (k < items.length - 1 && a + items[k].n / 2 < sum / 2)
      a += items[k++].n;
    const r = a / sum;
    if (w * 1.85 >= h) {
      split(items.slice(0, k), x, y, w * r, h);
      split(items.slice(k), x + w * r, y, w * (1 - r), h);
    } else {
      split(items.slice(0, k), x, y, w, h * r);
      split(items.slice(k), x, y + h * r, w, h * (1 - r));
    }
  }
  split(tiles, 0, 0, 100, 100);
  return data.total ? map : hint("Немає даних", "No data");
}
const cats = {
  Images: "Зображення",
  Video: "Відео",
  Audio: "Аудіо",
  Programs: "Програми",
  Documents: "Документи",
  Archives: "Архіви",
  Code: "Код",
  Other: "Інше",
};
export async function scan(v) {
  const path = v.target || v.folder;
  const status = box("wb-hint");
  const stop = button(t("Зупинити", "Stop"), () => run("ScanStop"));
  const age = field(String(days));
  age.type = "number";
  age.min = 1;
  age.max = 36500;
  const analyze = async (duplicates) => {
    if (!age.checkValidity() || !age.value) {
      age.reportValidity();
      return;
    }
    days = Number(age.value);
    v.set(
      row(stop, status),
      hint(
        "Обчислення логічних розмірів без переходу за посиланнями…",
        "Calculating logical sizes without following links…",
      ),
    );
    v.cleanup = () => run("ScanStop");
    const timer = setInterval(async () => {
      try {
        const [count, hashed] = await run("ScanProgress");
        status.textContent =
          count.toLocaleString() +
          t(" об’єктів", " items") +
          " · " +
          hashed +
          " BLAKE3";
      } catch {
        clearInterval(timer);
      }
    }, 450);
    try {
      const data = await run("Scan", { path, days, duplicates });
      if (!v.live()) return;
      last = { data, duplicates, days };
      folderSizes(data.sizes);
      show(data, duplicates);
    } catch (e) {
      v.set(toolbar, status);
      throw e;
    } finally {
      clearInterval(timer);
      v.cleanup = null;
    }
  };
  const toolbar = row(
    button(t("Сканувати", "Scan"), () => analyze(false), "primary"),
    button(t("З пошуком дублікатів", "Include duplicates"), () =>
      analyze(true),
    ),
    t("Не відкривали, днів", "Not accessed, days"),
    age,
  );
  const up = path.slice(0, path.lastIndexOf("\\"));
  if (up && path.length > 3)
    toolbar.prepend(
      button("↑", () => v.switch("scan", up.length === 2 ? up + "\\" : up)),
    );
  function show(d, duplicates) {
    const body = box("wb-stack");
    const tabs = row();
    function file(p) {
      const b = button(p, () => rpc({ Properties: p }), "wb-link");
      b.title = p;
      return b;
    }
    function folder(p) {
      const b = button(p, () => v.switch("scan", p), "wb-link");
      b.title = p;
      return b;
    }
    function list(rows, isDir = false) {
      return rows.length
        ? table(
            [t("Шлях", "Path"), t("Розмір", "Size")],
            rows.map(([n, p]) => [isDir ? folder(p) : file(p), size(n)]),
          )
        : hint("Немає результатів", "No results");
    }
    const categories = () =>
      box(
        "wb-stack",
        ...Object.entries(d.categories)
          .sort((a, b) => b[1] - a[1])
          .map(([k, n], i) => {
            const bar = box("wb-fill");
            bar.style.width = (n / (d.total || 1)) * 100 + "%";
            bar.style.background = colors[i % colors.length];
            return box(
              "wb-card",
              row(
                t(cats[k], k),
                size(n),
                Math.round((n / (d.total || 1)) * 100) + "%",
              ),
              box("wb-meter", bar),
            );
          }),
      );
    const views = [
      [t("Карта", "Map"), () => treemap(d, v)],
      [t("Категорії", "Categories"), categories],
      [t("Найбільші", "Largest"), () => list(d.largest)],
      [t("Папки", "Folders"), () => list(d.folders, true)],
      [
        t("Порожні", "Empty") + " · " + d.emptyCount,
        () =>
          d.empty.length
            ? table(
                [t("Папка", "Folder")],
                d.empty.map((p) => [folder(p)]),
              )
            : hint("Немає порожніх папок", "No empty folders"),
      ],
      [
        t("Старі", "Old") + " · " + d.stale,
        () =>
          box(
            "",
            hint(
              "Останній доступ за даними Windows. Час може бути неточним.",
              "Windows last access timestamp may be inaccurate.",
            ),
            list(d.old),
          ),
      ],
      [
        t("Дублікати", "Duplicates"),
        () =>
          duplicates
            ? box(
                "",
                hint(
                  "BLAKE3 · копій " + d.copies + " · " + size(d.redundant),
                  "BLAKE3 · copies " + d.copies + " · " + size(d.redundant),
                ),
                table(
                  ["A", "B", t("Розмір", "Size")],
                  d.matches.map(([n, a, b]) => [file(a), file(b), size(n)]),
                ),
              )
            : button(t("Перевірити за BLAKE3", "Check with BLAKE3"), () =>
                analyze(true),
              ),
      ],
    ];
    for (const [title, make] of views) {
      const b = button(title, () => {
        for (const x of tabs.children) x.classList.toggle("on", x === b);
        body.replaceChildren(make());
      });
      tabs.append(b);
    }
    (duplicates ? tabs.lastChild : tabs.firstChild).click();
    v.set(
      toolbar,
      row(
        metric(t("Обсяг", "Size"), size(d.total)),
        metric(t("Файли", "Files"), d.files),
        metric(t("Пропущено", "Skipped"), d.skipped),
      ),
      tabs,
      body,
      hint(
        "До 200 результатів. Папка відкриває вкладену карту, файл — властивості.",
        "Up to 200 results. Select folders to drill down or files for properties.",
      ),
    );
    if (d.limited)
      body.before(
        hint(
          "Хешування обмежено першими 250 000 файлів.",
          "Hashing limited to the first 250,000 files.",
        ),
      );
  }
  if (v.target) return analyze(false);
  if (last?.data.root === path) show(last.data, last.duplicates);
  else
    v.set(
      toolbar,
      hint(
        "Виберіть сканування для побудови карти та показу розміру папок у списку. Пошук дублікатів додатково читає файли однакового розміру.",
        "Scan to map usage and annotate folder sizes. Duplicate detection additionally reads equal-size files.",
      ),
    );
}
