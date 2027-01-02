// A real Chrome with the extension in it. Set CHROME to the browser to use.
import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { mkdtemp, rm } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import type { Readable, Writable } from "node:stream";

const PROGRAMS: Partial<Record<NodeJS.Platform, string>> = {
  darwin: "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
  linux: "google-chrome",
};

type Target = { targetId: string; type: string; url: string };

export type Browser = Awaited<ReturnType<typeof launch>>;
export type Page = Awaited<ReturnType<Browser["open"]>>;

/** Starts Chrome with a new profile and the extension in `folder`. */
export async function launch(folder: string) {
  const profile = await mkdtemp(join(tmpdir(), "lens-chrome-"));
  const program = spawn(
    process.env.CHROME ?? PROGRAMS[process.platform]!,
    [
      "--headless=new",
      "--no-first-run",
      "--remote-debugging-pipe",
      "--enable-unsafe-extension-debugging",
      "--host-resolver-rules=MAP *.test 127.0.0.1",
      `--user-data-dir=${profile}`,
    ],
    { stdio: ["ignore", "ignore", "ignore", "pipe", "pipe"] },
  );
  const send = connect(program.stdio[3] as Writable, program.stdio[4] as Readable);
  const loading = send("Extensions.loadUnpacked", { path: folder });
  loading.catch(() => program.kill()); // Chrome would keep the failed test from ending.
  const extension: string = (await loading).id;
  // A press before the worker's first run has no listener to go to.
  for (let ready = false; !ready; ) {
    ready = await worker()
      .then(({ run }) => run("chrome.action.onClicked.hasListeners()"))
      .catch(() => false);
  }
  return { extension, worker, open, close };

  async function close() {
    const closed = new Promise((resolve) => program.once("exit", resolve));
    await send("Browser.close");
    await closed;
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

  function worker() {
    return attach((target) => target.type === "service_worker" && target.url.includes(extension));
  }

  async function open(address: string) {
    const { targetId } = await send("Target.createTarget", { url: address });
    const { run, move } = await attach((target) => target.targetId === targetId);
    // A page that is being replaced cannot answer.
    const until = (condition: string) => eventually(() => run(condition).catch(() => false), condition);
    const loaded = (address: string) =>
      until(`location.href === "${address}" && document.readyState === "complete" && !window.left`);
    await loaded(address);
    const tabs: { targetInfos: Target[] } = await send("Target.getTargets", { filter: [{ type: "tab" }] });
    const tab = tabs.targetInfos.find((target) => target.url === address)!;
    const badge = async () => {
      const { run } = await worker();
      return run(
        `chrome.tabs.query({ active: true }).then(([tab]) => chrome.action.getBadgeText({ tabId: tab.id }))`,
      );
    };
    // Every press changes the badge once the page has been told.
    const press = async () => {
      const before = await badge();
      await send("Extensions.triggerAction", { id: extension, targetId: tab.targetId });
      await eventually(async () => (await badge()) !== before, "the badge changed");
    };
    const go = async (address: string) => {
      await run(`window.left = true; location.href === "${address}" ? location.reload() : location.assign("${address}")`);
      await loaded(address);
    };
    const front = () => send("Target.activateTarget", { targetId });
    const close = () => send("Target.closeTarget", { targetId });
    const frame = async (host: string) => {
      const { run } = await attach((target) => target.type === "iframe" && target.url.includes(host));
      return { run, until: (condition: string) => eventually(() => run(condition), condition) };
    };
    return { run, move, until, press, badge, go, front, close, frame };
  }
}

export async function eventually(check: () => Promise<boolean>, condition: string) {
  for (let i = 0; i < 400; i++) {
    if (await check()) return;
    await new Promise((resolve) => setTimeout(resolve, 50));
  }
  assert.fail(`never true: ${condition}`);
}

/** Chrome DevTools Protocol over the pipe: JSON messages that end with a zero byte. */
function connect(input: Writable, output: Readable) {
  const waiting = new Map<number, { resolve: (result: any) => void; reject: (error: Error) => void }>();
  let id = 0;
  let buffer = "";
  output.setEncoding("utf8").on("data", (data: string) => {
    const messages = (buffer + data).split("\0");
    buffer = messages.pop()!;
    for (const message of messages.map((text) => JSON.parse(text))) {
      const { resolve, reject } = waiting.get(message.id) ?? {};
      waiting.delete(message.id);
      if (message.error) reject?.(new Error(message.error.message));
      else resolve?.(message.result);
    }
  });
  return (method: string, params = {}, sessionId?: string) =>
    new Promise<any>((resolve, reject) => {
      waiting.set(++id, { resolve, reject });
      input.write(`${JSON.stringify({ id, method, params, sessionId })}\0`);
    });
}
