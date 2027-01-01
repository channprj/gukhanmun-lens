import init, { WasmGukhanmun } from "./vendor/gukhanmun_wasm.js";

// The same result as the gukhanmun program in the desktop lens. The loanword dictionary stays out because it
// reads Korean words as foreign names: 平和會義 becomes 다이라화회의.
const OPTIONS = {
  preset: "ko-kr",
  numerals: "hangul-phonetic",
  homophoneWindow: "off",
  firstOccurrenceWindow: "off",
};

// A year written digit by digit, with the month and day after it: 二〇二六年 一二月 二三日. The converter would read it
// as 이공이륙년 일이월 이삼일, and its options that write digits also turn 三一運動 into 31운동 or 二千萬 into 20000000.
const DIGIT = "[〇○零一二三四五六七八九]";
const DATE = new RegExp(`${DIGIT}{4}年(?:\\s*${DIGIT}{1,2}月(?!\\s*${DIGIT}*十)(?:\\s*${DIGIT}{1,2}日)?)?`, "g");
const inDigits = (date) =>
  date.replace(new RegExp(DIGIT, "g"), (digit) => Math.max(0, "〇一二三四五六七八九".indexOf(digit)));

/** Returns a function from mixed-script text to hangul. `read(name)` gives the bytes of a file in `vendor/`. */
export async function loadConverter(read) {
  const [wasm, dictionary] = await Promise.all([read("gukhanmun_wasm_bg.wasm"), read("stdict.fst")]);
  await init({ module_or_path: wasm });
  const converter = new WasmGukhanmun(OPTIONS, [{ format: "fst", bytes: new Uint8Array(dictionary) }]);
  return (text) => converter.convert(text.replace(DATE, inDigits), "text");
}
