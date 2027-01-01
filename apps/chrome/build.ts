// Puts everything but the compiled code in dist/, the folder that Chrome loads.
import { cpSync, rmSync } from "node:fs";
import { basename, join } from "node:path";

const at = (path: string) => join(import.meta.dirname, path);

rmSync(at("dist"), { recursive: true, force: true });
cpSync(at("static"), at("dist"), { recursive: true });
for (const file of [
  "node_modules/@gukhanmun/wasm/dist/wasm/web/gukhanmun_wasm.js",
  "node_modules/@gukhanmun/wasm/dist/wasm/web/gukhanmun_wasm_bg.wasm",
  "node_modules/@gukhanmun/stdict-fst/dist/stdict.fst",
  "../../crates/lens-gukhanmun/readings.gukfst",
  "../../LICENSE",
]) {
  cpSync(at(file), at(`dist/${basename(file)}`));
}
