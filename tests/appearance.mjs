// Run with node --test tests/appearance.mjs. The real decoder runs in tests/browser.ps1.
import {test} from "node:test";
import assert from "node:assert/strict";
import {readFile, readdir} from "node:fs/promises";
import {dimensions, artwork} from "../ui/tools/portraits.js";

test("the Viter icon atlases and application icon have the expected dimensions", async()=>{
  for(const pack of ["glass","graphite","spectrum","languages","web","formats"]){
    const data=await readFile("ui/icons/"+pack+".png");
    assert.deepEqual(dimensions(data),[1448,1086]);
    assert.equal(data[25],6,"RGBA PNG required for "+pack);
  }
  for(const f of ["viter-documents.png","viter-folders.png"]) {
    assert.deepEqual(dimensions(await readFile("ui/icons/"+f)),[1254,1254]);
  }
  assert.deepEqual(dimensions(await readFile("ui/icons/viter-files.png")),[128,128]);
  assert.equal(dimensions(await readFile("src-tauri/icons/viter-files.ico"))[2],"ico");
});

test("built-in controls use local, non-scripted SVGs", async()=>{
  const names=(await readdir("ui/icons")).filter(n=>n.endsWith(".svg"));
  assert.ok(names.length>=74);
  for(const name of names) {
    const text=await readFile("ui/icons/"+name,"utf8");
    assert.match(text,/^<svg .*viewBox="0 0 24 24"/,name);
    assert.doesNotMatch(text,/<script|href=|onload=|foreignObject|url\(/i,name);
  }
});

test("standard controls cover every Viter symbol with local Lucide assets", async()=>{
  const names=(await readdir("ui/icons")).filter(n=>n.endsWith(".svg"));
  const expected=new Set(names.map(n=>n==="sparkle.svg"?"star.svg":n));
  const standard=(await readdir("ui/icons/standard")).filter(n=>n.endsWith(".svg"));
  assert.deepEqual(new Set(standard),expected);
  for(const name of standard) {
    const text=await readFile("ui/icons/standard/"+name,"utf8");
    assert.match(text,/@license lucide-static/,name);
    assert.match(text,/<svg\s[^>]*viewBox="0 0 24 24"/,name);
    assert.doesNotMatch(text,/<script|href=|onload=|foreignObject|url\(/i,name);
  }
});

test("image preflight reads JPEG segments, GIF and WebP sizes",()=>{
  assert.deepEqual(dimensions(Uint8Array.of(255,216,255,224,0,4,0,0,255,194,0,8,8,0,32,0,64,1)),[64,32]);
  assert.deepEqual(dimensions(Buffer.from("47494638396180004000","hex")),[128,64]);
  const header=Buffer.alloc(30);
  header.write("RIFF....WEBPVP8X");
  header.writeUIntLE(999,24,3);
  header.writeUIntLE(519,27,3);
  assert.deepEqual(dimensions(header),[1000,520]);
  header[15]=76;
  header.writeUInt32LE((299<<14)+499,21);
  assert.deepEqual(dimensions(header),[500,300]);
  header[15]=32;
  header.writeUInt16LE(760,26);
  header.writeUInt16LE(820,28);
  assert.deepEqual(dimensions(header),[760,820]);
});

test("active content, corrupt data and oversized images are rejected before decoding",async()=>{
  const fake=new Blob(["<svg onload='alert(1)'></svg>"], {type:"image/png"});
  await assert.rejects(artwork(fake,false),e=>e==="format");
  assert.throws(()=>dimensions(Uint8Array.of(255,216,255,0)));
  const png=await readFile("ui/icons/viter-files.png");
  png.writeUInt32BE(90000,16);
  png.writeUInt32BE(12000,20);
  await assert.rejects(artwork(new Blob([png]),false),e=>e==="size");
});
