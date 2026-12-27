import {test} from "node:test";
import assert from "node:assert/strict";
import {readFile} from "node:fs/promises";
import {runInNewContext} from "node:vm";

const source = await readFile(new URL("../ui/tools/file-icons.js",import.meta.url),"utf8");
const png = "data:image/png;base64,YQ==";

function harness(reply) {
  const calls = [], frames = [];
  let Tag;
  runInNewContext(source, {
    HTMLElement: class {
      dataset = {};
      isConnected = true;
      style = {removeProperty() { delete this.backgroundImage; }};
    },
    customElements: {define(name, cls) { assert.equal(name, "viter-icon"); Tag = cls; }},
    requestAnimationFrame: f => frames.push(f),
    window: {__TAURI__: {core: {async invoke(cmd, {payload}) {
      assert.equal(cmd, "request");
      const {FileIcons:keys} = JSON.parse(payload);
      calls.push(keys);
      return JSON.stringify(await reply(keys));
    }}}},
  });
  const mount = (nativeIcon, iconVersion = "") => {
    const node = new Tag();
    node.dataset = {nativeIcon,iconVersion};
    node.connectedCallback();
    return node;
  };
  return {calls, frames, mount};
}

test("only visible unique keys are requested, at most sixteen per batch",async()=>{
  const {calls, frames, mount} = harness(keys=>keys.map(()=>png));
  const list = Array.from({length:48}, (_,i)=>mount(".ext"+(i%21)));
  const gone = mount(".gone");
  gone.isConnected = false;
  gone.disconnectedCallback();
  while (frames.length) await frames.shift()();
  assert.deepEqual(calls.map(v=>v.length),[16,5]);
  assert.ok(list.every(node=>node.dataset.ready===""));
  assert.equal(mount(".ext0").dataset.ready,"");
  assert.equal(frames.length,0);
});

test("version changes, stale responses and non-PNG results retain a safe fallback",async()=>{
  const {calls, frames, mount} = harness(()=>[calls.length===1 ? png : "https://example.invalid/icon"]);
  const el = mount("C:\\file.ico","1");
  const first = frames.shift()();
  el.dataset.iconVersion = "2";
  el.attributeChangedCallback();
  await first;
  while (frames.length) await frames.shift()();
  assert.equal(calls.length,2);
  assert.equal(el.style.backgroundImage,undefined);
  assert.equal(el.dataset.ready,undefined);
  assert.equal(mount("C:\\file.ico","1").dataset.ready,"");
  assert.equal(mount("C:\\file.ico","2").dataset.ready,undefined);
  assert.equal(frames.length,0);
});
