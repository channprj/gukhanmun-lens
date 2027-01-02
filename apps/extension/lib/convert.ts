import standard from "@gukhanmun/stdict-fst/stdict.fst?url&no-inline";

import corrections from "../../../crates/lens-gukhanmun/readings.gukfst?url&no-inline";
// The package chooses between its builds with import(), which a service worker cannot run.
import init, { WasmGukhanmun } from "../node_modules/@gukhanmun/wasm/dist/wasm/web/gukhanmun_wasm.js";

// The same readings as the gukhanmun program in the desktop lens. The loanword dictionary stays out because it
// reads Korean words as foreign names: 平和會義 becomes 다이라화회의.
const OPTIONS = {
  preset: "ko-kr",
  numerals: "hangul-phonetic",
  homophoneWindow: "off",
  firstOccurrenceWindow: "off",
  // The default reads 昨年末 as 작연말 instead of 작년말.
  segmentation: "eager",
};

// A year written digit by digit, with the month and day after it: 二〇二六年 一二月 二三日. The converter would read it
// as 이공이륙년 일이월 이삼일, and its options that write digits also turn 三一運動 into 31운동 or 二千萬 into 20000000.
const DIGIT = "[〇○零一二三四五六七八九]";
const DATE = new RegExp(`(?<!${DIGIT})${DIGIT}{4}年(?:\\s*${DIGIT}{1,2}月(?!\\s*${DIGIT}*十)(?:\\s*${DIGIT}{1,2}日)?)?`, "g");
const inDigits = (date: string) =>
  date.replace(new RegExp(DIGIT, "g"), (digit) => String(Math.max(0, "〇一二三四五六七八九".indexOf(digit))));

// The converter would read 十年前 as 십연전 and 千兩 as 천량. 年 begins another word in 同一年齡 and 100萬 年金, but not in
// 1997年金融危機 and 30 年金利.
const NUMBER = "[0-9０-９〇○零一二三四五六七八九十百千萬万億兆]";
const YEAR = new RegExp(`(?<=${NUMBER}\\s?)年(?!齡|輩|俸|鑑|譜|長者|少者|(?<=\\s年)金(?![利庫婚]))`, "g");
// 一兩日 is not money.
const MONEY = new RegExp(`(?<=${NUMBER})兩(?![\\u{3400}-\\u{9fff}\\u{f900}-\\u{faff}\\u{20000}-\\u{3ffff}])`, "gu");

/** Returns a function from mixed-script text to hangul. */
export async function loadConverter() {
  const read = async (file: string) => (await fetch(file)).arrayBuffer();
  // An earlier dictionary wins: readings.gukfst corrects stdict.fst, which reads 八日 as 파일.
  const [, ...dictionaries] = await Promise.all([init(), read(corrections), read(standard)]);
  const converter = new WasmGukhanmun(
    OPTIONS,
    dictionaries.map((bytes) => ({ format: "fst", bytes: new Uint8Array(bytes) })),
  );
  return (text: string) =>
    converter.convert(text.replace(DATE, inDigits).replace(YEAR, "년").replace(MONEY, "냥"), "text");
}
