// The WebKit of Safari with the extension in it.
import { execFileSync, spawn } from "node:child_process";
import { once } from "node:events";
import { mkdir } from "node:fs/promises";
import { dirname, join } from "node:path";
import { createInterface } from "node:readline";

import { type Browser, commands, eventually, type Page } from "./browser.ts";

export async function launch(): Promise<Browser> {
  const executable = join(import.meta.dirname, "../node_modules/.cache/safari");
  const source = join(import.meta.dirname, "safari.swift");
  const target = "arm64-apple-macosx15.4";
  await mkdir(dirname(executable), { recursive: true });
  execFileSync("swiftc", ["-warnings-as-errors", "-swift-version", "6", "-target", target, source, "-o", executable]);
  const program = spawn(executable, { stdio: ["pipe", "pipe", "ignore"] });
  const exit = once(program, "exit");
  const { send: write, answer } = commands(program, (command) => program.stdin.write(`${JSON.stringify(command)}\n`));
  createInterface(program.stdout).on("line", (line) => {
    const { id, result, error } = JSON.parse(line);
    answer(id, result, error);
  });
  const send = (command: string, options = {}) => write({ command, ...options });

  const loading = send("load", { url: `file://${join(import.meta.dirname, "../dist/safari")}/` });
  loading.catch(() => program.kill()); // The program would keep the failed test from ending.
  const settings: string = await loading;
  // Nothing outside can evaluate in the background script, but a page of the extension has the same APIs.
  const { run } = attach(await send("open", { url: settings }));
  return { settings, forbidden: "about:blank", run, open, close };

  async function close() {
    program.stdin.end();
    await exit;
  }

  function attach(tab: number, frame?: string) {
    const run = (expression: string) => send("run", { tab, frame, expression });
    // A page that is being replaced cannot answer, and an element cannot leave its page.
    const until = (condition: string) => eventually(() => run(`!!(await (${condition}))`).catch(() => false), condition);
    return { run, until };
  }

  async function open(address: string): Promise<Page> {
    const tab: number = await send("open", { url: address });
    const badge = () => send("badge", { tab });
    return {
      ...attach(tab),
      badge,
      // Every press changes the badge once the page has been told.
      press: async () => {
        const before = await badge();
        await send("press", { tab });
        await eventually(async () => (await badge()) !== before, "the badge changed");
      },
      go: (address) => send("go", { tab, url: address }),
      front: () => send("front", { tab }),
      move: (x, y) => send("move", { tab, x, y }),
      frame: async (host) => attach(tab, host),
      close: () => send("close", { tab }),
    };
  }
}
