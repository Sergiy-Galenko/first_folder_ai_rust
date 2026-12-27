// Only mounted rows request native icons. Keep one bounded batch in flight,
// including across re-renders, and never write an old result to a recycled row.
const cache = new Map();
const pending = new Set();
let bytes = 0, scheduled = false, busy = false;
const keyOf = node => node.dataset.nativeIcon + "\0" + node.dataset.iconVersion;

function remember(key, image) {
  const value = typeof image === "string" && /^data:image\/png;base64,[A-Za-z0-9+/]+=*$/.test(image)
    ? image : "";
  cache.set(key, value);
  bytes += value.length;
  while (cache.size > 384 || bytes > 8 * 1024 * 1024) {
    const oldest = cache.keys().next().value;
    bytes -= cache.get(oldest).length;
    cache.delete(oldest);
  }
}

function cached(node) {
  const key = keyOf(node);
  const image = cache.get(key);
  if (image === undefined) return false;
  cache.delete(key);
  cache.set(key, image);
  if (image) {
    node.style.backgroundImage = 'url("' + image + '")';
    node.dataset.ready = "";
  }
  return true;
}

function schedule() {
  if (!scheduled && !busy && pending.size) {
    scheduled = true;
    requestAnimationFrame(flush);
  }
}

async function flush() {
  scheduled = false;
  const batch = new Map();
  for (const node of pending) {
    if (!node.isConnected || cached(node)) pending.delete(node);
    else if (batch.size < 16) batch.set(keyOf(node), node.dataset.nativeIcon);
  }
  if (!batch.size) return;
  busy = true;
  let result = [];
  try {
    const payload = JSON.stringify({FileIcons: [...batch.values()]});
    result = JSON.parse(await window.__TAURI__.core.invoke("request", {payload}));
  } catch {
    // A failed lookup keeps the immediately available themed icon.
  } finally {
    let i = 0;
    for (const key of batch.keys()) remember(key, result?.[i++]);
    busy = false;
    schedule();
  }
}

customElements.define("viter-icon", class extends HTMLElement {
  static observedAttributes = ["data-native-icon", "data-icon-version"];
  connectedCallback() {
    if (this.dataset.nativeIcon && !cached(this)) {
      pending.add(this);
      schedule();
    }
  }
  attributeChangedCallback() {
    pending.delete(this);
    this.style.removeProperty("background-image");
    delete this.dataset.ready;
    if (this.isConnected) this.connectedCallback();
  }
  disconnectedCallback() { pending.delete(this); }
});
