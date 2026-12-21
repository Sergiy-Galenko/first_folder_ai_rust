import {
  box,
  node,
  row,
  t,
  hint,
  field,
  button,
  pre,
  flow,
  rpc,
  bridge,
  fail,
} from "./base.js";
import { select, labeled, review, previewArea } from "./files.js";

const intents = {
  summary: ["Короткий опис", "Summary"],
  sort: ["Розкласти за змістом", "Sort by content"],
  rename: ["Розумні назви", "Suggest names"],
  tags: ["Теги", "Tags"],
  photos: ["Предмети на фото", "Identify objects"],
  chat: ["Чат із документами", "Document chat"],
  translate: ["Переклад", "Translate"],
};
const groups = [
  [
    "Фінанси",
    "Finance",
    /рахунок|invoice|payment|банків|оплат|бюджет|budget|вартість|кошторис/i,
  ],
  [
    "Навчання",
    "Study",
    /студент|університет|курсова|лекці|диплом|освіта|university|lecture|student|education/i,
  ],
  [
    "Договори",
    "Contracts",
    /замовник|договір|договор|contract|agreement|зобов’яз/i,
  ],
  [
    "Робота",
    "Work",
    /проєкт|project|звіт|report|зустріч|meeting|резюме|resume/i,
  ],
  [
    "Програмування",
    "Code",
    /function |SELECT .* FROM |fn main|const |class |import |pub fn/i,
  ],
  [
    "Подорожі",
    "Travel",
    /подорож|мандрів|travel|рейс|flight|квиток|ticket|бронювання/i,
  ],
];
function keywords(text) {
  const counts = new Map();
  for (const word of text.toLowerCase().match(/[\p{L}]{4,}/gu) || []) {
    if (
      /^(that|this|from|with|have|того|який|яких|буде|також|було|після|його|вона|були|вони)$/.test(
        word,
      )
    )
      continue;
    counts.set(word, (counts.get(word) || 0) + 1);
  }
  return [...counts]
    .sort((a, b) => b[1] - a[1])
    .slice(0, 6)
    .map(([s]) => s);
}
function safeName(s) {
  const value = String(s)
    .normalize()
    .replace(/[\x00-\x1f<>:"/\\|?*]+/g, " ")
    .replace(/\s+/g, " ")
    .trim()
    .slice(0, 90)
    .replace(/[ .]+$/, "");
  if (!value || value.startsWith("."))
    throw Error(t("Неприпустима назва", "Invalid name"));
  return value;
}
function classify(text) {
  const topic = groups.find(([, __, r]) => r.test(text));
  return topic ? t(topic[0], topic[1]) : t("Інші документи", "Other documents");
}
function suggest(kind, text) {
  const lines = text
    .split(/[\n.!?]+/)
    .map((s) => s.trim())
    .filter(Boolean);
  if (kind === "sort") return classify(text);
  if (kind === "tags") return [classify(text), ...keywords(text)].join(", ");
  if (kind === "rename")
    return (lines.find((l) => l.length >= 5) || text)
      .replace(/^#+\s*/, "")
      .slice(0, 75);
  return lines.slice(0, 3).join(". ").slice(0, 560);
}
function findEvidence(docs, query) {
  const terms = query.toLowerCase().match(/[\p{L}\d]{2,}/gu) || [];
  const quotes = docs
    .flatMap((d) =>
      d.text.split(/[\n.!?]+/).map((s) => ({
        text: d.entry.name + " · " + s.trim().slice(0, 520),
        score: terms.filter((term) => s.toLowerCase().includes(term)).length,
      })),
    )
    .filter((r) => r.score)
    .sort((a, b) => b.score - a.score);
  return (
    quotes
      .slice(0, 5)
      .map((x) => x.text)
      .join("\n\n") ||
    t(
      "У тексті немає збігів. Спробуйте інші слова.",
      "No matching excerpts. Try other keywords.",
    )
  );
}
async function read(entry) {
  if (entry.dir)
    throw Error(entry.name + " · " + t("виберіть файл", "select a file"));
  const [url, text] =
    entry.ext === "pdf"
      ? await rpc({ Pdf: [entry.path, entry.version, 0] })
      : await rpc({ Preview: [entry.path, entry.version, 1024] });
  if (url.startsWith("data:image/"))
    return { entry, image: url.split(",")[1], text: "" };
  if (!text.trim())
    throw Error(
      entry.name + " · " + t("немає тексту для аналізу", "no preview text"),
    );
  return { entry, text };
}
function pieces(text) {
  const arr = [];
  while (text.length > 4500) {
    let i = text.lastIndexOf("\n", 4500);
    if (i < 2000) i = text.lastIndexOf(" ", 4500);
    if (i < 2000) i = 4500;
    arr.push(text.slice(0, i));
    text = text.slice(i);
  }
  return [...arr, text];
}
export async function assistant(v) {
  const model = select([["", t("Локальні правила", "Local rules")]]);
  const tasks = select(
    Object.entries(intents).map(([k, [uk, en]]) => [k, t(uk, en)]),
  );
  const question = field(
    "",
    t("Запитайте про вибрані документи", "Ask about the selected documents"),
  );
  const language = field(t("англійська", "Ukrainian"));
  const { result: out, clear, render } = previewArea(v),
    log = box("wb-stack"),
    state = box("wb-hint");
  const result = box("wb-stack");
  let history = [],
    token = 0;
  const chatField = labeled(t("Запитання", "Question"), question),
    languageField = labeled(t("Мова перекладу", "Translate to"), language);
  const notice = box("wb-hint");
  model.ariaLabel = t("Модель", "Model");
  tasks.ariaLabel = t("Завдання", "Task");
  state.setAttribute("role", "status");
  const refresh = async () => {
    const previous = model.value;
    model.disabled = true;
    try {
      const models = await flow("models");
      model.length = 1;
      for (const m of models) model.add(new Option(m, m));
      if (models.includes(previous)) model.value = previous;
      state.textContent = models.length
        ? "Ollama · 127.0.0.1 · " + models.length
        : t("Ollama не має локальних моделей", "No installed Ollama models");
    } catch {
      model.length = 1;
      state.textContent = t(
        "Ollama недоступна. Запустіть ollama serve для чату, перекладу й аналізу фото.",
        "Ollama unavailable. Run ollama serve for chat, translation and image analysis.",
      );
    } finally {
      model.disabled = false;
      if (model.value !== previous) update();
    }
  };
  function update() {
    token++;
    result.replaceChildren();
    clear();
    chatField.hidden = tasks.value !== "chat";
    languageField.hidden = tasks.value !== "translate";
    log.hidden = tasks.value !== "chat";
    notice.textContent = model.value
      ? t(
          "Лише локальний Ollama. Аналізуємо уривки тексту або першу сторінку PDF. Для зображень потрібна модель із підтримкою фото.",
          "Local Ollama only. Uses text excerpts or the first PDF page. Images require a vision model.",
        )
      : t(
          "Без моделі доступні ключові слова, категорії, заголовки, уривки та пошук цитат. Для перекладу й фото виберіть модель Ollama.",
          "Model-free mode offers keywords, categories, headings, excerpts and quote search. Select an Ollama model for translation and photos.",
        );
  }
  tasks.onchange = model.onchange = update;
  async function generate() {
    const kind = tasks.value,
      m = model.value,
      q = question.value.trim(),
      lang = language.value.trim();
    const id = ++token,
      live = () => v.live() && token === id;
    result.replaceChildren();
    clear();
    if (!v.paths.length || v.paths.length > 32)
      throw Error(t("Виберіть від 1 до 32 файлів", "Select 1–32 files"));
    if (kind === "chat" && !q)
      throw Error(t("Введіть запитання", "Enter a question"));
    if (!m && ["translate", "photos"].includes(kind))
      throw Error(
        t("Потрібна локальна модель Ollama", "Select an Ollama model"),
      );
    if (kind === "translate" && (!lang || lang.length > 60))
      throw Error("Language");
    const entries = await flow("entries", { paths: v.paths });
    const docs = [];
    for (const e of entries) {
      if (!live()) return;
      const d = await read(e);
      if (d.image && !m)
        throw Error(
          t(
            "Для фото й PDF потрібна модель з підтримкою зображень",
            "Select a vision model for images and PDF",
          ),
        );
      if (kind === "photos" && !d.image)
        throw Error(t("Виберіть зображення", "Select images"));
      docs.push(d);
    }
    const agent = (prompt, images = [], structured = false) =>
      flow("chat", { model: m, prompt, images, structured });
    const locale = t("Ukrainian", "English");
    if (kind === "chat") {
      const images = docs.filter((d) => d.image).map((d) => d.image);
      const evidence = docs.map((d) => [
        d.entry.name,
        d.text.slice(0, Math.floor(12500 / docs.length)),
      ]);
      const answer = m
        ? await agent(
            "Answer in " +
              locale +
              " and cite source filenames. Conversation: " +
              JSON.stringify(history.slice(-4)).slice(-2400) +
              "\nQuestion: " +
              q +
              "\nSources: " +
              JSON.stringify(evidence),
            images,
          )
        : findEvidence(docs, q);
      if (!live()) return;
      history.push([q, answer]);
      log.prepend(box("wb-card", node("strong", "", q), pre(answer)));
      if (question.value.trim() === q) question.value = "";
      return;
    }
    const suggested = [];
    for (const [i, d] of docs.entries()) {
      if (!live()) return;
      const { entry: e, image, text } = d;
      state.textContent = i + 1 + " / " + docs.length + " · " + e.name;
      let answer;
      if (kind === "translate") {
        if (image || text.endsWith("… [256 KiB]") || text.endsWith("\n…"))
          throw Error(
            t(
              "Виберіть повний текстовий документ до 256 КіБ",
              "Select an untruncated text document up to 256 KiB",
            ),
          );
        const translated = [];
        for (const chunk of pieces(text)) {
          if (!live()) return;
          translated.push(
            await agent(
              "Translate this text into " +
                lang +
                ". Return only the complete translation. Preserve line breaks.\n" +
                chunk,
            ),
          );
        }
        answer = translated.join("\n");
      } else if (m) {
        const task = {
          photos:
            "List visible objects in the image, without inferring identities.",
          summary: "Summarize in three short sentences.",
          sort: "Return one short topical category for a folder name.",
          tags: "Suggest up to six tags separated by commas.",
          rename: "Return a short descriptive filename without extension.",
        }[kind];
        answer = await agent(
          "Respond in " +
            locale +
            ". " +
            task +
            " No extra commentary. Source: " +
            JSON.stringify([e.name, text.slice(0, 12500)]),
          image ? [image] : [],
        );
      } else answer = suggest(kind, text);
      if (!live()) return;
      if (["summary", "translate", "photos"].includes(kind)) {
        const save = button(t("Зберегти як TXT", "Save TXT"), async () => {
          const dest = path.value;
          if (confirm(t("Створити файл?\n", "Create file?\n") + dest)) {
            await flow("export", { dest, replacement: answer });
            bridge();
            save.textContent = "✓";
          }
        });
        const path = field(e.path + "." + kind + ".txt");
        path.ariaLabel = t("Шлях для збереження", "Save path") + " · " + e.name;
        result.append(
          box("wb-card", node("b", "", e.name), pre(answer), row(path, save)),
        );
      } else {
        const val =
          kind === "tags"
            ? [
                ...new Set(
                  [...(e.tags || "").split(","), ...answer.split(/[,\n]/)]
                    .map((s) => s.trim())
                    .filter(Boolean),
                ),
              ]
                .join(", ")
                .slice(0, 480)
            : safeName(answer);
        const input = field(val),
          check = node("input", "");
        check.type = "checkbox";
        check.checked = true;
        check.ariaLabel = t("Включити", "Include") + " · " + e.name;
        input.ariaLabel = t("Пропозиція", "Suggestion") + " · " + e.name;
        const suffix =
          kind === "rename" && e.ext
            ? e.name.slice(e.name.lastIndexOf("."))
            : "";
        suggested.push({ e, input, check, suffix });
        result.append(
          box("wb-card", row(check, node("b", "", e.name)), row(input, suffix)),
        );
      }
    }
    state.textContent = "✓ " + docs.length;
    if (!suggested.length) return;
    result.prepend(
      row(
        button(
          t("Перевірити зміни", "Review changes"),
          () =>
            render(async (current) => {
              const items = suggested.filter((a) => a.check.checked);
              if (!items.length)
                throw Error(t("Виберіть зміни", "Select changes"));
              if (kind === "tags") {
                const data = items.map(({ e, input }) => [e, input.value]);
                return box(
                  "wb-stack",
                  pre(data.map(([e, s]) => e.name + " → " + s).join("\n")),
                  row(
                    button(
                      t("Застосувати теги", "Apply tags"),
                      async () => {
                        v.busy = true;
                        try {
                          await flow("labels", { labels: data });
                          bridge();
                          if (current()) out.replaceChildren(pre("✓"));
                        } finally {
                          v.busy = false;
                        }
                      },
                      "primary",
                    ),
                  ),
                );
              }
              const dests = items.map(
                ({ e, input, suffix }) =>
                  e.path.slice(0, e.path.lastIndexOf("\\") + 1) +
                  safeName(input.value) +
                  (kind === "sort" ? "\\" + e.name : suffix),
              );
              const plan = await rpc({
                Plan: [
                  kind === "sort" ? "move" : "rename",
                  items.map((a) => a.e),
                  dests,
                ],
              });
              if (current()) return review(v, plan);
            }),
          "primary",
        ),
      ),
    );
  }
  const generateButton = button(t("Виконати", "Run"), generate, "primary");
  result.oninput = clear;
  question.onkeydown = (e) => {
    if (e.key === "Enter" && !e.isComposing) {
      e.preventDefault();
      generateButton.click();
    }
  };
  const listen = button(t("Голос · 7 с", "Voice · 7 s"), async () => {
    state.textContent = t("Слухаю…", "Listening…");
    const cmd = await flow("voice");
    if (!v.live()) return;
    state.textContent = "✓ " + cmd;
    if (["queue", "history", "files", "sync", "editor"].includes(cmd)) {
      await v.switch(cmd);
      return;
    }
    if (cmd === "storage") {
      await v.switch("scan");
      return;
    }
    if (Object.hasOwn(intents, cmd)) {
      tasks.value = cmd;
      update();
    }
  });
  v.set(
    row(
      node("b", "", String(v.paths.length) + t(" вибрано", " selected")),
      model,
      button("↻ Ollama", refresh),
    ),
    state,
    notice,
    row(tasks, listen, generateButton),
    chatField,
    languageField,
    node(
      "details",
      "",
      node(
        "summary",
        "",
        t("Голосові команди Windows", "Windows voice commands"),
      ),
      hint(
        "Скажіть англійською назву дії. Голос лише вибирає інструмент.",
        "Speak an English action. Voice selects a tool only.",
      ),
      pre(
        "summary · tags · sort · rename · photos · translate · chat\nfiles · queue · sync · history · editor · storage",
      ),
    ),
    out,
    result,
    log,
  );
  update();
  await refresh();
}
