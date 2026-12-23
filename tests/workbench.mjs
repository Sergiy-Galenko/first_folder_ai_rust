// Optional DOM regression tests for Node.js 24 with jsdom in npm's temporary cache.
// npm exec --yes --ignore-scripts --package=jsdom@26.1.0 -- node tests/workbench.mjs
// Tauri calls are stubbed. No filesystem operations or real Git, Ollama or PowerShell sessions.
import { delimiter, basename } from "node:path";
import assert from "node:assert/strict";
import { createRequire } from "node:module";
const req = createRequire(import.meta.url);
// npm exec exposes the temporary package's .bin on PATH, not as an import root.
const roots = process.env.PATH.split(delimiter).filter(
  (dir) => basename(dir) === ".bin",
);
const { JSDOM } = req(req.resolve("jsdom", { paths: roots }));
const { window } = new JSDOM(
  '<main><nav><span id="tool-context" data-path="C:\\src" data-file="C:\\src\\a.txt" data-dir="false" data-en="true"></span><button id="files-tool"></button></nav><input id="tool-go" /><input id="tool-selection" /><div class="list"></div><dialog id="workbench"></dialog></main>',
  { pretendToBeVisual: true },
);
for (const k of [
  "window",
  "document",
  "Event",
  "Option",
  "MutationObserver",
  "KeyboardEvent",
  "requestAnimationFrame",
])
  globalThis[k] = window[k];
window.HTMLElement.prototype.scrollIntoView = function () {};
window.HTMLDialogElement.prototype.showModal = function () {
  this.open = true;
};
window.HTMLDialogElement.prototype.close = function () {
  this.open = false;
};
globalThis.confirm = () => true;
globalThis.setInterval = () => 1;
const $ = (s) => document.querySelector(s);
const $$ = (s) => [...document.querySelectorAll(s)];
const wait = () => new Promise((r) => setTimeout(r, 0));
const paths = ["C:\\src\\a.txt", "C:\\src\\b.txt"];
let selections = 0;
$("#tool-selection").oninput = (e) => {
  selections++;
  e.target.value = JSON.stringify(paths);
};
const requests = [];
let handler = async (r) => {
  if (r?.Tool?.kind === "History") return [];
  if (r === "CodeAvailable") return true;
  throw Error("Unexpected " + JSON.stringify(r).slice(0, 150));
};
window.__TAURI__ = {
  core: {
    invoke: async (name, { payload }) => {
      let req = JSON.parse(payload);
      requests.push(req);
      return JSON.stringify(await handler(req));
    },
  },
};
const { review, previewArea } = await import("../ui/tools/files.js");
const { button } = await import("../ui/tools/base.js");
const v = { live: () => true };
const area = previewArea(v);
let finish;
const slow = area.render(() => new Promise((resolve) => (finish = resolve)));
area.clear();
finish("stale");
await slow;
assert.equal(area.result.textContent, "");
const rejected = area.render(
  () => new Promise((_, reject) => (finish = reject)),
);
await area.render(() => "current");
finish(new Error("old"));
await rejected;
assert.equal(area.result.textContent, "current");
console.log("PASS delayed responses ignored on edit or replacement");
let clicks = 0;
const busy = button("work", () => {
  clicks++;
  return new Promise((resolve) => (finish = resolve));
});
const run = busy.onclick();
await busy.onclick();
assert.equal(clicks, 1);
finish();
await run;
assert.equal(busy.ariaBusy, "false");
console.log("PASS double click guarded");
const steps = Array.from({ length: 10000 }, (_, i) => ({
  source: { path: "C:\\src\\file" + i },
  dest: "C:\\dst\\file" + i,
  error: i === 0 ? "invalid" : "",
}));
const out = review(v, { id: 7, steps, action: "rename" });
assert.ok(
  out.querySelectorAll("*").length < 2000,
  "10k review keeps its DOM bounded",
);
document.body.append(out);
assert.equal($$("tbody tr").length, 100);
assert.equal($("tbody input").disabled, true);
assert.equal($("thead input").checked, true);
$("tbody tr:nth-child(2) input").click();
assert.equal($("thead input").indeterminate, true);
$('button[title="Next page"]').click();
assert.equal(
  $("tbody tr:nth-child(1) td:nth-child(2) div").title,
  "C:\\src\\file100",
);
$("tbody tr:nth-child(1) input").click();
$('button[title="Previous page"]').click();
assert.equal($("tbody tr:nth-child(2) input").checked, false);
const initialHandler = handler;
handler = (r) => (r.Run ? { steps: [] } : initialHandler(r));
await $(".primary").onclick();
assert.deepEqual(requests.at(-1).Run, [7, [0, 1, 100]]);
out.remove();
const out2 = review(v, { id: 8, steps, action: "rename" });
document.body.append(out2);
$("thead input").click();
assert.equal($(".primary").disabled, true);
$("thead input").click();
assert.equal($(".primary").disabled, false);
assert.equal($("tbody input").checked, false);
out2.remove();
console.log(
  "PASS paginated selection, bulk select, invalid rows, cross-page persistence, exact skip indices",
);
const collision = { name: "report.txt", ext: "txt", version: "1", path: "C:\\dst\\report.txt", size: 96, modified:"2026-12-01" };
const conflictSteps = steps.slice(0, 4).map((s,i)=>({...s,source:{...collision, path:s.source.path}, conflict:i===1||i===3}));
const testPlan = review(v, {id:9, steps:conflictSteps, action:"move"});
document.body.append(testPlan);
handler = r => r.Conflicts ? [[1,collision],[3,collision]] :
  r.Preview ? ["","<b>safe text preview</b>"] : r.Run ? {steps:[]} : initialHandler(r);
const compareButton = $$("button").find(b=>b.textContent.startsWith("Compare conflicts"));
await compareButton.onclick();
await wait();
assert.equal($$(".pair-card").length,2);
assert.equal($(".pair-card pre").textContent,"<b>safe text preview</b>");
assert.equal($(".pair-card pre b"),null);
$(".pair-all input").click();
$(".pair-options button:last-child").click();
$(".pair-actions .primary").click();
assert.deepEqual($$("tbody input").map(b=>b.checked),[false,false,true,false]);
await compareButton.onclick();
$(".pair-options button").click();
$(".pair-actions button:not(.primary)").click();
assert.equal($("tbody tr:nth-child(2) input").checked,false);
await testPlan.querySelector(".primary").onclick();
assert.deepEqual(requests.at(-1).Run,[9,[0,1,3]]);
testPlan.remove();
handler=initialHandler;
console.log("PASS conflict preview, apply only to conflicts, cancel and preserve invalid rows");
await import("../ui/tools/main.js");
$("#files-tool").click();
await wait();
const tool = async (id) => {
  const btn = $('[data-tool="' + id + '"]');
  assert(btn);
  btn.click();
  await wait();
};
assert.equal($("#workbench").open, true);
assert.equal(selections, 1);
assert.equal(document.activeElement.dataset.tool, "files");
document.activeElement.dispatchEvent(
  new KeyboardEvent("keydown", { key: "ArrowDown", bubbles: true }),
);
assert.equal(document.activeElement.dataset.tool, "rename");
assert.equal($(".wb-rail button.on").dataset.tool, "files");
document.activeElement.dispatchEvent(
  new KeyboardEvent("keydown", { key: "End", bubbles: true }),
);
assert.equal(document.activeElement.dataset.tool, "smart");
assert.equal($(".wb-code-link").hidden, false);
console.log("PASS keyboard navigation and VS Code availability");
assert.equal($(".wb-rail button.on").dataset.tool, "files");
assert.equal($$(".wb-rail i").length, 18);
handler = (r) =>
  r.Flow?.op === "entries"
    ? new Promise((resolve) => (finish = resolve))
    : initialHandler(r);
$(".primary").click();
await wait();
$(".flow-label input[type=text], .flow-label input:not([type])").dispatchEvent(
  new Event("input", { bubbles: true }),
);
finish([{ name: "a", path: "a" }]);
await wait();
assert.equal(requests.filter((r) => r.Plan).length, 0);
console.log("PASS stale copy preview discarded before creating a plan");
handler = (r) =>
  r.Flow?.op === "rename"
    ? new Promise((resolve) => (finish = resolve))
    : initialHandler(r);
await tool("rename");
$(".flow-label input").dispatchEvent(new Event("input", { bubbles: true }));
finish({ id: 1, steps, action: "rename" });
await wait();
assert.equal($("tbody"), null);
console.log("PASS stale rename preview discarded, no Apply button");
await tool("sync");
const target = $$(".flow-label input")[1];
target.value = "C:\\dst";
handler = (r) =>
  r.Flow?.op === "sync"
    ? new Promise((resolve) => (finish = resolve))
    : initialHandler(r);
$(".primary").click();
await wait();
target.value = "C:\\changed";
target.dispatchEvent(new Event("input", { bubbles: true }));
finish({ plan: { id: 2, steps, action: "copy" }, conflicts: [] });
await wait();
assert.equal($("tbody"), null);
console.log("PASS stale sync preview discarded");
handler = (r) =>
  r.Tool?.kind === "Text"
    ? { text: "line 1\r\nline 2", digest: "abc" }
    : r.Tool?.kind === "Write"
      ? "def"
      : initialHandler(r);
await tool("editor");
const editor = $("textarea");
assert.ok(editor);
editor.value += "\nline 3";
editor.dispatchEvent(new Event("input"));
assert.equal($(".primary").disabled, false);
await $(".primary").onclick();
assert.equal($(".primary").disabled, true);
assert.equal(
  requests.find((r) => r.Tool?.kind === "Write").Tool.text,
  "line 1\r\nline 2\r\nline 3",
);
editor.value += "unsaved";
editor.dispatchEvent(new Event("input"));
globalThis.confirm = () => false;
await tool("scan");
assert.equal($(".wb-rail button.on").dataset.tool, "editor");
globalThis.confirm = () => true;
await tool("scan");
assert.equal($(".wb-rail button.on").dataset.tool, "scan");
assert.equal(selections, 2);
console.log(
  "PASS editor CRLF, disable Save on success, guard dirty navigation, no unused selection queries",
);

handler = (r) =>
  r.Tool?.kind === "Git"
    ? {
        root: "C:\\src",
        branch: "main",
        files: [
          [" M", "a.txt", paths[0]],
          [" M", "b.txt", paths[1]],
        ],
      }
    : r.Tool?.kind === "Diff"
      ? r.Tool.path === paths[0]
        ? new Promise((resolve) => (finish = resolve))
        : "second"
      : initialHandler(r);
await tool("git");
$$(".wb-files button")[0].click();
await wait();
$$(".wb-files button")[1].click();
await wait();
finish("first");
await wait();
assert.equal($(".wb-detail pre").textContent.trim(), "second");
assert.equal($(".wb-files .on").title, paths[1]);
console.log("PASS latest Git diff wins");
handler = (r) =>
  r.Tool?.kind === "Hex" ? { bytes: [1, 2], size: 111 } : initialHandler(r);
await tool("hex");
const addr = $(".wb-input");
addr.value = "09_invalid";
addr.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter" }));
await wait();
assert.equal($("#wb-error").hidden, false);
assert.equal(requests.filter((r) => r.Tool?.kind === "Hex").length, 1);
console.log("PASS rejects malformed hexadecimal offset");
handler = (r) =>
  r.Flow?.op === "models"
    ? ["my-model"]
    : r.Flow?.op === "entries"
      ? [{ path: "C:\\src\\a.txt", name: "a.txt", ext: "txt" }]
      : r.Preview
        ? ["", "Test document example."]
        : r.Plan
          ? new Promise((resolve) => (finish = resolve))
          : initialHandler(r);
await tool("assistant");
const models = $$("select")[0],
  tasks = $$("select")[1];
tasks.value = "rename";
tasks.dispatchEvent(new Event("change"));
$(".primary").click();
await wait();
$$(".primary")[1].click();
await wait();
$(".wb-card .wb-input").dispatchEvent(new Event("input", { bubbles: true }));
finish({ id: 77, steps, action: "rename" });
await wait();
assert.equal($("tbody"), null);
models.value = "my-model";
models.dispatchEvent(new Event("change"));
$$("button")
  .find((b) => b.textContent.includes("Ollama"))
  .click();
await wait();
assert.equal(models.value, "my-model");
console.log(
  "PASS stale AI proposal discarded, Ollama model preserved on refresh",
);
handler = (r) =>
  r.Load
    ? ""
    : r.Flow?.op === "downloads"
      ? "C:\\src"
      : r.Flow?.op === "rules"
        ? []
        : r.Save
          ? null
          : initialHandler(r);
await tool("rules");
const folder = $(".flow-label input");
folder.value = "C:\\second";
$(".primary").click();
await wait();
$$("button")
  .find((b) => b.textContent === "Save rules")
  .click();
await wait();
folder.value = "C:\\unsaved";
$$("button")
  .find((b) => b.textContent === "Disable all")
  .click();
await wait();
const saved = JSON.parse(requests.filter((r) => r.Save).at(-1).Save[1]);
assert.equal(saved.dest, "C:\\second");
assert.equal(saved.enabled, false);
console.log("PASS disabling rules preserves last saved folder");
$(".wb-close").click();
await wait();
assert.equal($("#workbench").open, false);
assert.equal($("#workbench").childElementCount, 0);
console.log("PASS closed dialog releases DOM");
window.close();
