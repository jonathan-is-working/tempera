// Runs the Rust color engine (engine/) in the page. Nothing is sent to a server.
let wasm;

export async function startEngine() {
  const bytes = await (await fetch("engine.wasm")).arrayBuffer();
  wasm = (await WebAssembly.instantiate(bytes, {})).instance.exports;
  wasm.start(crypto.getRandomValues(new Uint32Array(1))[0]);
}

function send(route, bytes) {
  const ptr = wasm.alloc(bytes.length);
  new Uint8Array(wasm.memory.buffer, ptr, bytes.length).set(bytes);
  const length = wasm[route](ptr, bytes.length);
  // Read the pointer after the call: memory may have moved while it ran.
  const reply = new Uint8Array(wasm.memory.buffer, wasm.reply_ptr(), length);
  const data = JSON.parse(new TextDecoder().decode(reply));
  if (data.error) throw new Error(data.error);
  return data;
}

export const call = (request) => send("call", new TextEncoder().encode(JSON.stringify(request)));

function shrink(picture, size) {
  const scale = Math.min(1, size / Math.max(picture.width, picture.height));
  const canvas = document.createElement("canvas");
  canvas.width = Math.max(1, Math.round(picture.width * scale));
  canvas.height = Math.max(1, Math.round(picture.height * scale));
  canvas.getContext("2d", { willReadFrequently: true }).drawImage(picture, 0, 0, canvas.width, canvas.height);
  return canvas;
}

/**
 * The browser decodes the image and shrinks it, so any format it can show works.
 * Returns the new state, the picture to display, and the small copy the colors were read from.
 */
export async function useImage(file) {
  const bitmap = await createImageBitmap(file).catch(() => {
    throw new Error("This file is not an image the browser can read");
  });
  const [picture, small] = [shrink(bitmap, 800), shrink(bitmap, 320)];
  bitmap.close();
  const png = await new Promise((done) => { small.toBlob(done, "image/png"); });
  return { state: send("use_image", new Uint8Array(await png.arrayBuffer())), picture, small };
}
