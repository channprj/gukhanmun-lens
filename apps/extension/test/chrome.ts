// A real Chrome with the extension in it. Set CHROME to the browser to use.
import { type ChildProcess, spawn } from "node:child_process";
import { once } from "node:events";
import { mkdtemp, rm } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import type { Readable, Writable } from "node:stream";

import { type Browser, commands, eventually, type Page } from "./browser.ts";

const PROGRAMS: Partial<Record<NodeJS.Platform, string>> = {
  darwin: "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
  linux: "google-chrome",
};

type Target = { targetId: string; type: string; url: string };

export async function launch(): Promise<Browser> {
  const profile = await mkdtemp(join(tmpdir(), "lens-chrome-"));
  const program = spawn(
    process.env.CHROME ?? PROGRAMS[process.platform]!,
    [
      "--headless=new",
      "--no-first-run",
      "--remote-debugging-pipe",
      "--enable-unsafe-extension-debugging",
      `--user-data-dir=${profile}`,
    ],
    { stdio: ["ignore", "ignore", "ignore", "pipe", "pipe"] },
  );
  const exit = once(program, "exit");
  const send = connect(program);
  const loading = send("Extensions.loadUnpacked", { path: join(import.meta.dirname, "../dist/chrome") });
  loading.catch(() => program.kill()); // Chrome would keep the failed test from ending.
  const extension: string = (await loading).id;
  // A press before the worker's first run has no listener to go to.
  const listens = () => run("chrome.action.onClicked.hasListeners()").catch(() => false);
  await eventually(listens, "the worker listens to the button");
  return { settings: `chrome-extension://${extension}/options.html`, forbidden: "chrome://version/", run, open, close };

  async function close() {
    await send("Browser.close").catch(() => {}); // It may be gone before it answers.
    await exit;
    await rm(profile, { recursive: true, force: true, maxRetries: 5 });
  }

  async function attach(matches: (target: Target) => boolean) {
    const { targetInfos }: { targetInfos: Target[] } = await send("Target.getTargets");
    const { targetId } = targetInfos.find(matches)!;
    const { sessionId } = await send("Target.attachToTarget", { targetId, flatten: true });
    const run = async (expression: string) => {
      const options = { expression, awaitPromise: true, returnByValue: true };
      const { result, exceptionDetails } = await send("Runtime.evaluate", options, sessionId);
      if (exceptionDetails) throw new Error(exceptionDetails.exception?.description ?? exceptionDetails.text);
      return result.value;
    };
    const move = (x: number, y: number) => send("Input.dispatchMouseEvent", { type: "mouseMoved", x, y }, sessionId);
    return { targetId, run, move };
  }

  async function run(expression: string) {
    const worker = await attach((target) => target.type === "service_worker" && target.url.includes(extension));
    return worker.run(expression);
  }

  async function open(address: string): Promise<Page> {
    const { targetId } = await send("Target.createTarget", { url: address });
    const page = await attach((target) => target.targetId === targetId);
    // A page that is being replaced cannot answer.
    const until = (condition: string) => eventually(() => page.run(condition).catch(() => false), condition);
    const loaded = (address: string) =>
      until(`location.href === "${address}" && document.readyState === "complete" && !window.left`);
    await loaded(address);
    const tabs: { targetInfos: Target[] } = await send("Target.getTargets", { filter: [{ type: "tab" }] });
    const tab = tabs.targetInfos.find((target) => target.url === address)!;
    const badge = () =>
      run("chrome.tabs.query({ active: true }).then(([tab]) => chrome.action.getBadgeText({ tabId: tab.id }))");
    // Every press changes the badge once the page has been told.
    const press = async () => {
      const before = await badge();
      await send("Extensions.triggerAction", { id: extension, targetId: tab.targetId });
      await eventually(async () => (await badge()) !== before, "the badge changed");
    };
    const go = async (address: string) => {
      await page.run(`window.left = true; location.href === "${address}" ? location.reload() : location.assign("${address}")`);
      await loaded(address);
    };
    const front = () => send("Target.activateTarget", { targetId });
    const close = () => send("Target.closeTarget", { targetId });
    const frame = async (host: string) => {
      const { run } = await attach((target) => target.type === "iframe" && target.url.includes(host));
      return { run, until: (condition: string) => eventually(() => run(condition), condition) };
    };
    return { ...page, until, press, badge, go, front, close, frame };
  }
}

/** Chrome DevTools Protocol over the pipe: JSON messages that end with a zero byte. */
function connect(program: ChildProcess) {
  const input = program.stdio[3] as Writable;
  const output = program.stdio[4] as Readable;
  const { send, answer } = commands(program, (command) => input.write(`${JSON.stringify(command)}\0`));
  let buffer = "";
  output.setEncoding("utf8").on("data", (data: string) => {
    const messages = (buffer + data).split("\0");
    buffer = messages.pop()!;
    for (const { id, result, error } of messages.map((text) => JSON.parse(text))) answer(id, result, error?.message);
  });
  return (method: string, params = {}, sessionId?: string) => send({ method, params, sessionId });
}
