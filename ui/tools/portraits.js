// Read dimensions before asking Chromium to allocate the decoded pixel buffer.
export function dimensions(header) {
  const view = new DataView(header.buffer, header.byteOffset, header.byteLength);
  const is = (...bytes) => bytes.every((v,i) => header[i] === v);
  if (is(137,80,78,71,13,10,26,10)) return [view.getUint32(16),view.getUint32(20)];
  if (is(71,73,70,56)) return [view.getUint16(6,true),view.getUint16(8,true)];
  if (is(0,0,1,0) && view.getUint16(4,true)) return [256,256,"ico"];
  if (is(82,73,70,70) && String.fromCharCode(...header.subarray(8,15))==="WEBPVP8") {
    if (header[15]===88) {
      const int24 = (at) => view.getUint16(at,true) + view.getUint8(at+2)*65536;
      return [1+int24(24),1+int24(27)];
    }
    if (header[15]===76) {
      const packed = view.getUint32(21,true);
      return [1+(packed & 16383),1+((packed>>>14) & 16383)];
    }
    if (header[15]===32) return [view.getUint16(26,true)&16383,view.getUint16(28,true)&16383];
  }
  if (is(255,216,255)) {
    for (let at=2;at<header.length-8;) {
      if (header[at++]!==255) break;
      while (header[at]===255) at++;
      const marker=header[at++];
      if (marker===218 || marker===217) break;
      if (marker>=192 && marker<=207 && ![196,200,204].includes(marker))
        return [view.getUint16(at+5),view.getUint16(at+3)];
      const length=view.getUint16(at);
      if (length<2) break;
      at+=length;
    }
  }
  throw "format";
}

// Decode one frame and strip metadata and paths before saving a local copy.
export async function artwork(file, icon) {
  if (!file || !file.size || file.size > 20 * 1024 * 1024) throw "size";
  const head = new Uint8Array(await file.slice(0, 1024*1024).arrayBuffer());
  const [w,h,kind]=dimensions(head);
  if (!w || !h || w*h>48000000) throw "size";
  // Never hand a user-controlled MIME type or URL to the page.
  const blob = file.slice(0, file.size, kind==="ico" ? "image/x-icon" : "application/octet-stream");
  const bitmap = await createImageBitmap(blob);
  try {
    const {width, height} = bitmap;
    if (!width || !height || width * height > 48000000) throw "size";
    const longest = icon ? 192 : 2560;
    const scale = Math.min(1,longest/Math.max(width,height));
    const canvas = document.createElement("canvas");
    canvas.width = Math.max(1,Math.round(width * scale));
    canvas.height = Math.max(1,Math.round(height * scale));
    const ctx = canvas.getContext("2d");
    ctx.imageSmoothingQuality = "high";
    ctx.drawImage(bitmap,0,0,canvas.width,canvas.height);
    for (const quality of [.91, .78, .60]) {
      const data = canvas.toDataURL("image/webp",quality);
      if (data.length <= (icon ? 160000 : 3600000)) return data;
    }
    throw "size";
  } finally { bitmap.close(); }
}
