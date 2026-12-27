// WebView2 integration checks. Uses a new test directory and an isolated browser profile.
// Run via tests/browser.ps1. No personal files or global display settings are changed.
import assert from "node:assert/strict";
import {writeFile, readFile, access} from "node:fs/promises";
import {join, resolve} from "node:path";
import {setTimeout as wait} from "node:timers/promises";

const root = process.env.VITER_FIXTURE;
const version = JSON.parse(await readFile("package.json", "utf8")).version;
await access(join(root, ".viter-test"));
const port = Number(process.env.VITER_CDP_PORT);
async function retry(probe, detail) {
  for(let i=0;i<100;i++){
    const value=await probe();
    if(value) return value;
    await wait(120);
  }
  throw Error("Timeout: "+detail);
}
const page=await retry(async()=>{
  try{
    const pages=await (await fetch("http://127.0.0.1:"+port+"/json/list")).json();
    return pages.find(p=>p.type==="page" && /^https?:\/\/tauri\.localhost\//.test(p.url));
  }catch{return null}
},"local WebView2");
const socket=new WebSocket(page.webSocketDebuggerUrl);
await new Promise((resolve,reject)=>{socket.onopen=resolve;socket.onerror=reject});
const pending=new Map(), errors=[];
let id=0;
socket.onmessage=({data})=>{
  const msg=JSON.parse(data);
  if(msg.method==="Runtime.exceptionThrown") errors.push(msg.params.exceptionDetails.exception?.description);
  if(!pending.has(msg.id)) return;
  const {resolve,reject}=pending.get(msg.id);
  pending.delete(msg.id);
  if(msg.error) reject(Error(msg.error.message)); else resolve(msg.result);
};
function call(method,params={}){
  id++;
  return new Promise((resolve,reject)=>{
    pending.set(id,{resolve,reject});
    socket.send(JSON.stringify({id,method,params}));
  });
}
async function js(expression){
  const r=await call("Runtime.evaluate",{expression,returnByValue:true,awaitPromise:true});
  if(r.exceptionDetails) throw Error(r.exceptionDetails.exception?.description || expression);
  return r.result.value;
}
const until=(expression)=>retry(()=>js(expression),expression);
const check=async (name,expr)=>{
  const value=await js(expr);
  assert.ok(value,name+" failed: "+expr);
  console.log("PASS",name);
};
async function click(selector){
  await until('!!document.querySelector('+JSON.stringify(selector)+')');
  await js('document.querySelector('+JSON.stringify(selector)+').click()');
  await wait(180);
}
const action=(name)=>click('[data-act="'+name+'"]');
const shot=async(name)=>writeFile(join(root,name+".png"),Buffer.from((await call("Page.captureScreenshot",{format:"png"})).data,"base64"));
async function key(key,code=key,modifiers=0){
  for(const type of ["keyDown","keyUp"]) await call("Input.dispatchKeyEvent",{type,key,code,modifiers});
  await wait(130);
}
async function mouse(type,x,y,buttons){
  await call("Input.dispatchMouseEvent",{type,x,y,button:"left",buttons,clickCount:1});
}
const box=selector=>js("document.querySelector("+JSON.stringify(selector)+").getBoundingClientRect().toJSON()");
async function upload(file) {
  const {root}=await call("DOM.getDocument");
  const {nodeId}=await call("DOM.querySelector",{nodeId:root.nodeId,selector:"#art-file"});
  await call("DOM.setFileInputFiles",{nodeId,files:[resolve(file)]});
  await wait(380);
}
async function folderStyle() {
  await js('document.querySelector("#list0 .item").dispatchEvent(new MouseEvent("contextmenu",{bubbles:true,clientX:300,clientY:150,button:2}))');
  await action("foldercolor");
}
async function reload() {
  await wait(420);
  await call("Page.reload",{ignoreCache:true});
  await wait(800);
  await until('document.querySelector("#list0 .sheet")?.dataset.total > 100');
}
try{
  await call("Runtime.enable");
  await call("Accessibility.enable");
  await until('document.querySelector("#list0 .sheet")?.dataset.total > 100');
  await until('!!document.querySelector("#dialog[open] .welcome")');
  await check("first launch has three style previews",'document.querySelectorAll(".welcome .desktop-choices button").length===3 && document.querySelector("#desktop-ask").getAttribute("aria-checked")==="false"');
  await shot("choose-style");
  await action("desktop-ask");
  await call("Emulation.setEmulatedMedia",{features:[{name:"prefers-color-scheme",value:"light"}]});
  await action("desktop:macos");
  await until('!!document.querySelector("main[data-desktop=macos][data-traffic] .mode1")');
  await check("macOS toolbar and three accessible window controls", 'document.querySelectorAll(".traffic button[aria-label]").length===3 && document.querySelector(".traffic").offsetWidth>0 && document.querySelector("nav").getBoundingClientRect().top < document.querySelector("article header").getBoundingClientRect().top');
  await wait(360);
  await shot("macos");
  await until('!!list0.querySelector(".exe viter-icon[data-ready]") && !!list0.querySelector(".ico viter-icon[data-ready]")');
  await check("EXE and ICO have real Windows icons", '["exe","ico"].every(e=>getComputedStyle(list0.querySelector("."+e+" viter-icon")).backgroundImage.includes("data:image/png;base64,"))');
  await check("file formats and languages have distinct tiles", '[".py .ft-languages.slot-0",".ts .ft-languages.slot-2",".rs .ft-languages.slot-3",".html .ft-web.slot-0",".pdf .ft-formats.slot-3",".zip .ft-formats.slot-6"].every(s=>list0.querySelector(s))');
  await shot("file-icons");
  await click(".finder-title button");
  await check("compact title opens full path",'document.querySelector("#address-input").value.toLowerCase().endsWith("files")');
  await key("Escape");
  await call("Emulation.setDeviceMetricsOverride",{width:640,height:480,deviceScaleFactor:2,mobile:false});
  await wait(350);
  const controls=await js('Array.from(document.querySelectorAll(".traffic button")).map(b=>{const r=b.getBoundingClientRect();const e=document.elementFromPoint(r.x+r.width/2,r.y+r.height/2);return {width:r.width,right:r.right,hit:e?.getAttribute("data-window"),expected:b.dataset.window,top:e?.outerHTML.slice(0,75)};})');
  const back=await box("nav [data-act=back]");
  assert.ok(controls.length===3 && controls.every(c=>c.width>=20 && c.hit===c.expected && c.right<=back.left),JSON.stringify({controls,back}));
  console.log("PASS macOS window buttons stay accessible at 200%");
  await shot("macos-small");
  await call("Emulation.clearDeviceMetricsOverride");
  await call("Emulation.setEmulatedMedia",{features:[]});
  await reload();
  await check("optional repeat remembers the current style",'!!document.querySelector(".welcome #desktop-macos[aria-pressed=true]") && document.querySelector("#desktop-ask").getAttribute("aria-checked")==="true"');
  await action("desktop-ask");
  await action("desktop:linux");
  await until('!!document.querySelector("main[data-desktop=linux]:not([data-traffic]) .mode1")');
  await reload();
  await check("Linux remembered without startup prompt",'!!document.querySelector("main[data-desktop=linux] .mode1") && !document.querySelector("dialog[open]")');
  await shot("linux");
  await action("settings");
  await action("desktop:windows");
  await key("Escape");
  await until('!!document.querySelector("main[data-desktop=windows] .mode0")');
  await reload();
  await check("Windows list and native frame restored",'!!document.querySelector("main[data-desktop=windows]:not([data-traffic]) .mode0") && !document.querySelector("dialog[open]")');
  await shot("windows");
  await check("translucent window default", 'getComputedStyle(document.querySelector("main")).backgroundColor==="rgba(0, 0, 0, 0)" && !wallpaper.style.backgroundImage && parseInt(getComputedStyle(wallpaper).getPropertyValue("--surface"))<100');
  async function iconMode(i) {
    await action("settings");
    assert.equal(await js('document.querySelector(".update-settings strong").innerText.trim()'), "Viter Files "+version);
    await js('(()=>{const s=document.getElementById("file-icon-mode");s.selectedIndex='+i+';s.dispatchEvent(new Event("change",{bubbles:true}))})()');
    await wait(280);
    await key("Escape");
  }
  await iconMode(1);
  await until('!!list0.querySelector(".txt viter-icon[data-ready]")');
  await check("Windows associations take precedence", 'list0.querySelector(".txt viter-icon").dataset.nativeIcon===".txt"');
  await iconMode(2);
  await reload();
  await check("pack only preference survives reload", '!list0.querySelector("viter-icon,.filetype")');
  const searchIcon='getComputedStyle(document.querySelector("nav .search i")).maskImage';
  await check("custom icons by default",searchIcon+'.includes("/icons/search.svg") && !!list0.querySelector(".directory-icon") && !!list0.querySelector(".file-text .document-icon")');
  await action("settings");
  await check("five icon previews and one selection", 'document.querySelectorAll(".icon-samples").length===5 && document.querySelectorAll(".icon-choices [aria-pressed=true]").length===1 && !!document.querySelector("#icons-custom[aria-pressed=true] .directory-icon") && !!document.querySelector("#icons-standard[aria-pressed=false] .folder")');
  await shot("icon-sets");
  await js('(()=>{const field=document.querySelector("#find-setting"); field.value="іконки";field.dispatchEvent(new Event("input",{bubbles:true}))})()');
  await js('document.querySelector("#icons-standard").focus()');
  for (const type of ["keyDown","keyUp"]) {
    await call("Input.dispatchKeyEvent",{type,key:" ",code:"Space",windowsVirtualKeyCode:32});
  }
  await wait(240);
  await check("keyboard changes icon set and retains focus",'document.activeElement.id==="icons-standard" && document.activeElement.getAttribute("aria-pressed")==="true"');
  await check("settings search retains all icon choices",'document.querySelector("#find-setting").value==="іконки" && document.querySelectorAll(".icon-sets button:not([hidden])").length===5');
  await check("standard toolbar, folders and files update immediately",searchIcon+'.includes("/icons/standard/search.svg") && !!list0.querySelector(".glyph.folder .folder") && getComputedStyle(list0.querySelector(".file-text i")).maskImage.includes("/icons/standard/file-text.svg")');
  await key("Escape");
  await reload();
  await check("standard selection persists",searchIcon+'.includes("/icons/standard/search.svg") && !!list0.querySelector(".glyph.folder .folder")');
  await shot("standard-icons");
  await click("#queue-tool");
  await until('!!document.querySelector("#workbench[open] .wb-rail i")');
  await check("tools follow the icon set",'getComputedStyle(document.querySelector("#workbench .wb-rail i")).maskImage.includes("/icons/standard/")');
  await click("#workbench .wb-close");
  await action("mode:1");
  for (const pack of ["glass","graphite","spectrum"]) {
    await action("settings");
    await action("icons:"+pack);
    await check(pack+" is selected", 'document.querySelector("#icons-'+pack+'").getAttribute("aria-pressed")==="true"');
    await key("Escape");
    await reload();
    await until('!!document.querySelector("#list0 .pack-'+pack+'.glyph-folder")');
    const sprites=await js('Array.from(list0.querySelectorAll(".pack-'+pack+'"),e=>{const s=getComputedStyle(e);return [s.backgroundImage,s.backgroundPosition,s.opacity]})');
    assert.equal(new Set(sprites.map(s=>s[1])).size,12,pack+" needs distinct glyphs");
    assert.ok(sprites.every(s=>s[0].includes("/icons/"+pack+".png")),pack+" atlas");
    assert.ok(sprites.every(s=>pack==="glass" ? Number(s[2])>0 && Number(s[2])<1 : Number(s[2])===1));
    await check(pack+" keeps real thumbnails",'!!document.querySelector("#list0 .item img")');
    await shot(pack);
    await call("Emulation.setEmulatedMedia",{features:[{name:"prefers-color-scheme",value:"light"}]});
    await wait(280);
    await shot(pack+"-light");
    await call("Emulation.setEmulatedMedia",{features:[]});
    console.log("PASS",pack,"12 glyphs, opacity and persistence");
  }
  await action("mode:0");
  await folderStyle();
  await shot("folder-icons");
  await action("art-icon:4");
  await check("per-folder preset",'!!document.querySelector("#list0 .item .tile-4")');
  await folderStyle();
  await upload("tests/browser.mjs");
  await check("reject invalid picture", '!!document.querySelector(".art-warning")');
  await upload("src-tauri/icons/viter-files.ico");
  await check("use local ICO for folder", '!!document.querySelector("#list0 .personal-icon")');
  await action("settings");
  await action("icons:custom");
  await key("Escape");
  await reload();
  await check("returning to custom keeps individual folder icons",searchIcon+'.includes("/icons/search.svg") && !!list0.querySelector(".personal-icon") && !!list0.querySelector(".file-text .document-icon")');
  await action("settings");
  await action("background");
  await upload("ui/icons/viter-files.png");
  await until('wallpaper.style.backgroundImage.includes("data:image/webp")');
  await action("art-fit:2");
  await js('(()=>{const e=document.querySelector("#art-opacity");e.value=74;e.dispatchEvent(new Event("input",{bubbles:true}))})()');
  await shot("wallpaper");
  await action("art-apply");
  await reload();
  await check("custom icon survives reload", '!!document.querySelector("#list0 .personal-icon")');
  await check("custom background survives reload",'wallpaper.style.backgroundImage.includes("data:image/webp") && wallpaper.dataset.fit==="2" && wallpaper.style.getPropertyValue("--surface")==="74%"');
  await shot("personal");
  await action("settings");
  await action("background");
  await action("art-remove");
  await key("Escape");
  await check("Escape restores previous wallpaper",'wallpaper.style.backgroundImage.includes("data:image/webp")');
  await action("settings");
  await action("background");
  await action("art-default");
  await action("art-apply");
  await folderStyle();
  await action("art-reset");
  await reload();
  await check("restore Viter defaults",'!wallpaper.style.backgroundImage && !document.querySelector("#list0 .personal-icon")');
  await action("mode:3");
  await until('document.querySelector(".mode3 .list")?.scrollWidth > 12000');
  await click("#list0 .item");
  await key("End");
  await check("gallery End reveals a virtualized horizontal item",
    'list0.scrollLeft>100 && list0.scrollHeight<=list0.clientHeight+1 && !!document.getElementById(list0.ariaActiveDescendantElement?.id || list0.getAttribute("aria-activedescendant")) && list0.querySelectorAll(".item").length < 32');
  await key("ArrowLeft");
  await check("keyboard collection semantics",'list0.getAttribute("aria-orientation")==="horizontal" && +list0.querySelector(".cursor").getAttribute("aria-posinset") === Number(list0.querySelector(".sheet").dataset.total)-1');
  await key("Home");
  await wait(300);
  await shot("gallery");
  await action("mode:1");
  await wait(200);
  const first=await box("#list0 .item"), list=await box("#list0");
  await mouse("mousePressed",list.x+3,list.y+4,1);
  await mouse("mouseMoved",first.right+first.width*.6,first.bottom+20,1);
  await wait(160);
  await check("marquee live feedback",'document.querySelectorAll("[data-sweep=true]").length===4');
  await mouse("mouseReleased",first.right+first.width*.6,first.bottom+20,0);
  await wait(220);
  await check("marquee commits four grid items",'document.querySelectorAll("#list0 .selected").length===4 && !document.querySelector(".selection-rect")');
  await mouse("mousePressed",list.x+3,list.y+4,1);
  await mouse("mouseMoved",first.right,list.bottom-2,1);
  await wait(340);
  await check("edge autoscroll",'list0.scrollTop>0');
  await key("Escape");
  await mouse("mouseReleased",first.right,list.bottom-2,0);
  await check("Escape clears marquee",'!document.querySelector(".selection-rect")');
  await key("Home");
  await action("mode:2");
  await until('document.querySelector(".miller-list") && list0.getAttribute("aria-busy")==="false"');
  await click("#list0 [data-row='0']");
  await until('document.querySelector("#list0 .sheet")?.dataset.total==="90"');
  await until('!![...document.querySelectorAll("#columns0 .miller-list")].at(-1)?.querySelector(".miller-entry")');
  await wait(480);
  await js('window.ancestor=[...document.querySelectorAll("#columns0 .miller-list")].at(-1);ancestor.scrollTop=120;list0.scrollTop=300');
  await wait(240);
  await check("independent directory scrolling",'ancestor.scrollTop===120 && list0.scrollTop===300');
  await shot("columns");
  await key("Home");
  await key("Enter");
  await until('document.querySelector("#list0 .sheet")?.dataset.total==="1"');
  await check("multi-level navigation",'document.querySelectorAll("#columns0 .miller-list").length>=2');
  await action("mode:0");
  await wait(420);
  await click("#list0 .item");
  await js("list0.focus()");
  const nodes=(await call("Accessibility.getFullAXTree")).nodes;
  const options=nodes.filter(n=>n.role?.value==="option" && n.name?.value?.includes("proof.txt"));
  assert.ok(options.some(o=>o.properties.some(p=>p.name==="selected" && p.value.value===true)), "Selected option in accessibility tree");
  console.log("PASS named selected file exposed to assistive technology");
  await action("settings");
  await action("panels");
  await shot("panels");
  await action("panel-down:0");
  await check("toolbar reordered", 'document.querySelector(".tools button").id==="developer"');
  await action("panel-show:0");
  await check("tool hidden",'document.querySelector("#developer").hidden');
  await action("panel-reset");
  await key("Escape");
  await js('document.querySelector("#dialog[open] [data-act=cancel]")?.click()');
  await wait(220);
  await action("settings");
  await action("import");
  async function provide(source){
    await js('(()=>{let t=document.querySelector("#profile-source");t.value='+JSON.stringify(source)+';t.dispatchEvent(new Event("input",{bubbles:true}))})()');
    await action("review-profile");
  }
  await provide("{bad json");
  await check("malformed import stays in review",'!!document.querySelector("#profile-source")&&!document.querySelector("[data-act=confirmimport]") && document.querySelector("#profile-notice").textContent.length>0');
  const legacy={en:false,theme:2,accent:2,font:16,row:40,zoom:88,mode:0,side:true,info:true,hidden:false,system:false,folders:true,binary:false,split:false,private:false,session:true,left:228,right:308,motion:true,thumbs:true,keys:{},profile:""};
  await provide(JSON.stringify([1,legacy]));
  await until('!!document.querySelector("[data-act=profile-next]")');
  await shot("comparison");
  await check("review before commit",'!document.querySelector("main.theme2")');
  await action("profile-next");
  await action("confirmimport");
  await until('!!document.querySelector("main.theme2")');
  console.log("PASS valid legacy profile explicitly confirmed");
  await key("Escape");
  await wait(250);
  await call("Emulation.setEmulatedMedia",{features:[{name:"forced-colors",value:"active"},{name:"prefers-reduced-motion",value:"reduce"}]});
  await call("Emulation.setDeviceMetricsOverride",{width:640,height:480,deviceScaleFactor:2,mobile:false});
  await js("list0.focus()");
  await key("Home");
  await wait(300);
  await check("forced colors at 640x480 device scale 2",'devicePixelRatio===2&&innerWidth===640&&matchMedia("(forced-colors:active)").matches&&document.documentElement.scrollWidth<=innerWidth');
  await shot("contrast");
  await action("settings");
  await check("icon set controls fit in high contrast at 200%",'Array.from(document.querySelectorAll(".icon-sets button")).every(b=>b.offsetWidth>0 && b.scrollWidth<=b.clientWidth && b.getBoundingClientRect().right<=innerWidth) && document.querySelectorAll(".icon-sets button[aria-pressed=true]").length===1');
  await shot("icon-contrast");
  await key("Escape");
  await js("list0.focus()");
  await key("F10","F10",8);
  await until('!!document.querySelector("dialog[open]")');
  const menu=await box("dialog[open]");
  assert.ok(menu.left>=0 && menu.top>=0 && menu.right<=641 && menu.bottom<=481,JSON.stringify(menu));
  console.log("PASS keyboard menu contained");
  await shot("menu");
  await key("Escape");
  await call("Emulation.clearDeviceMetricsOverride");
  await call("Emulation.setEmulatedMedia",{features:[]});
  assert.deepEqual(errors,[]);
} catch(err) {
  await shot("failure").catch(()=>{});
  console.error(errors,err);
  process.exitCode=1;
} finally { socket.close() }
