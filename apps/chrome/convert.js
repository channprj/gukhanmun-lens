import init, { WasmGukhanmun } from "./vendor/gukhanmun_wasm.js";

// The same result as the gukhanmun program in the desktop lens. The loanword dictionary stays out because it
// reads Korean words as foreign names: 平和會義 becomes 다이라화회의.
const OPTIONS = {
  preset: "ko-kr",
  numerals: "hangul-phonetic",
  homophoneWindow: "off",
  firstOccurrenceWindow: "off",
};

/** Returns a function from mixed-script text to hangul. `read(name)` gives the bytes of a file in `vendor/`. */
export async function loadConverter(read) {
  const [wasm, dictionary] = await Promise.all([read("gukhanmun_wasm_bg.wasm"), read("stdict.fst")]);
  await init({ module_or_path: wasm });
  const converter = new WasmGukhanmun(OPTIONS, [{ format: "fst", bytes: new Uint8Array(dictionary) }]);
  return (text) => converter.convert(text, "text");
}
