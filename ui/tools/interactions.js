// Coordinates stay relative to the whole virtual sheet, including unmounted items.
const clamp = (value, low, high) => Math.max(low, Math.min(high, value));
export function selectionBounds(a, b, cols, total, unit, width, horizontal) {
  const columns = horizontal ? total : cols;
  const step = horizontal ? unit : width / cols;
  const x = (v) => clamp(Math.floor(v / step), 0, columns - 1);
  const y = (v) => horizontal ? 0 : clamp(Math.floor(v / unit), 0, Math.ceil(total / cols) - 1);
  return { columns, left: x(Math.min(a.x, b.x)), right: x(Math.max(a.x, b.x)),
    first: y(Math.min(a.y, b.y)), last: y(Math.max(a.y, b.y)) };
}
const send = (value) => {
  const input = document.getElementById("file-gesture");
  if (!input) return;
  input.value = value;
  input.dispatchEvent(new Event("change", { bubbles: true }));
};
let drag, frame;
const box = document.createElement("div");
box.className = "selection-rect";
box.ariaHidden = "true";
const hint = document.createElement("div");
hint.className = "drag-hint";
hint.ariaHidden = "true";

function clear() {
  cancelAnimationFrame(frame);
  box.remove();
  hint.remove();
  document.querySelectorAll("[data-sweep], [data-drop]").forEach((item) => {
    delete item.dataset.sweep;
    delete item.dataset.drop;
  });
  drag = null;
}
function cancel() {
  if (!drag) return;
  clear();
  send("cancel");
}
function out() {
  if (!drag?.row || !drag.active) return;
  clear();
  send("out");
}
function sheetOf(d) {
  const sheet = d.list.querySelector(".sheet");
  return sheet && sheet.dataset.revision === d.revision ? sheet : null;
}
function mark(d, scrolling) {
  const sheet = sheetOf(d);
  if (!sheet || d.list.clientWidth === 0) return cancel();
  const r = d.list.getBoundingClientRect();
  const xMax = r.left + d.list.clientWidth, yMax = r.top + d.list.clientHeight;
  if (scrolling) {
    const speed = (p, lo, hi) => Math.round(clamp(p - hi + 28, 0, 32) - clamp(lo + 28 - p, 0, 32));
    if (d.horizontal) d.list.scrollLeft += speed(d.x, r.left, xMax);
    else d.list.scrollTop += speed(d.y, r.top, yMax);
  }
  const s = sheet.getBoundingClientRect();
  const x1 = clamp(s.left + d.start.x, r.left, xMax);
  const y1 = clamp(s.top + d.start.y, r.top, yMax);
  const x2 = clamp(d.x, r.left, xMax), y2 = clamp(d.y, r.top, yMax);
  Object.assign(box.style, {
    left: Math.min(x1, x2) + "px", top: Math.min(y1, y2) + "px",
    width: Math.abs(x2 - x1) + "px", height: Math.abs(y2 - y1) + "px"
  });
  const {cols,total,unit} = sheet.dataset;
  const b = selectionBounds(d.start, {x:x2-s.left, y:y2-s.top}, +cols,+total,+unit,s.width,d.horizontal);
  for (const item of sheet.querySelectorAll(".item")) {
    const ix = Number(item.dataset.row), row = Math.floor(ix / b.columns), col = ix % b.columns;
    const inside = row >= b.first && row <= b.last && col >= b.left && col <= b.right;
    const was = item.classList.contains("selected");
    item.dataset.sweep = String(d.toggle ? inside !== was : inside || (d.additive && was));
  }
  return {...b, pane: d.pane, revision: +d.revision, toggle: d.toggle, additive: d.additive};
}
function animate() {
  if (drag?.active && !drag.row && mark(drag,true)) frame = requestAnimationFrame(animate);
}
function dragHint(d,e) {
  const target = e.target.closest?.("[data-folder=true], [data-act^='go:'], [data-act=shelf], .list");
  const destination = target?.dataset.act?.slice(3) || target?.title;
  const shelf = target?.dataset.act === "shelf";
  const otherPane = target?.closest(".pane")?.dataset.pane !== String(d.pane);
  const valid = target && target !== d.row && (destination || otherPane);
  const copy = e.ctrlKey || (!e.shiftKey && destination &&
    destination.slice(0,2).toLowerCase() !== d.row.title.slice(0,2).toLowerCase());
  if (d.target !== target) {
    if (d.target) delete d.target.dataset.drop;
    if (valid) target.dataset.drop = "true";
    d.target = target;
  }
  const en = document.getElementById("tool-context")?.dataset.en === "true";
  hint.textContent = !valid ? (en ? "Drag outside to copy" : "Тягніть за межі вікна для копіювання")
    : shelf ? (en ? "Add to shelf" : "На полицю")
    : !destination && !e.ctrlKey && !e.shiftKey ? (en ? "To other pane" : "В іншу панель")
    : copy ? (en ? "Copy" : "Копіювати") : (en ? "Move" : "Перемістити");
  hint.style.left = Math.max(4, Math.min(innerWidth - hint.offsetWidth - 4,e.clientX+16))+"px";
  hint.style.top = Math.max(4, Math.min(innerHeight - hint.offsetHeight - 4,e.clientY+20))+"px";
}
window.addEventListener("mousedown", (e) => {
  cancel();
  if (e.button !== 0 || document.querySelector("dialog[open]")) return;
  const list=e.target.closest?.(".list");
  if (!list || e.target.closest("button, input, a, textarea, select, .busy")) return;
  const r = list.getBoundingClientRect(), sheet = list.querySelector(".sheet");
  if (!sheet || e.clientX >= r.left + list.clientWidth || e.clientY >= r.top + list.clientHeight) return;
  const s = sheet.getBoundingClientRect();
  drag = {list, revision: sheet.dataset.revision, pane: Number(list.closest(".pane").dataset.pane),
    start: {x:e.clientX-s.left, y:e.clientY-s.top}, x:e.clientX, y:e.clientY,
    row: e.altKey ? null : e.target.closest(".item"), toggle:e.ctrlKey, additive:e.shiftKey,
    horizontal: !!list.closest(".mode3")};
},true);
window.addEventListener("mousemove", (e) => {
  const d = drag;
  if (!d) return;
  if (!(e.buttons & 1)) return cancel();
  if (!d.active) {
    if (Math.hypot(e.clientX-d.x,e.clientY-d.y)<5) return;
    d.active = true;
    if (!d.row) send("begin");
    document.querySelector("main").append(d.row ? hint : box);
    if (!d.row) frame=requestAnimationFrame(animate);
  }
  d.x=e.clientX;
  d.y=e.clientY;
  if (d.row) {
    if (d.x<0 || d.y<0 || d.x>=innerWidth || d.y>=innerHeight) return out();
    dragHint(d,e);
  }
},true);
window.addEventListener("mouseout", (e) => {
  if (!e.relatedTarget && (e.buttons & 1)) out();
},true);
window.addEventListener("mouseup", (e) => {
  if (!drag || e.button!==0) return;
  if (drag.active && !drag.row) {
    drag.x=e.clientX;
    drag.y=e.clientY;
    const bounds=mark(drag,false);
    if (bounds) send(JSON.stringify(bounds));
  }
  clear();
},true);
window.addEventListener("blur", cancel);
window.addEventListener("keydown", (e)=>{
  if (!drag) return;
  const escape=e.key==="Escape";
  if (escape || !["Control","Shift","Alt"].includes(e.key)) cancel();
  if (escape) { e.preventDefault(); e.stopImmediatePropagation(); }
},true);
