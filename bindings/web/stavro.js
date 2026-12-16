export async function loadGraphics(url = new URL("./stavro.wasm", import.meta.url)) {
  const response = await fetch(url);
  if (!response.ok) throw new Error("SDK download failed");
  const { instance } = await WebAssembly.instantiate(await response.arrayBuffer(), {});
  const api = instance.exports;
  if (api.sg_abi() !== 1) throw new Error("Invalid SDK ABI");
  return api;
}
