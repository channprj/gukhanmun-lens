// A real Firefox with the extension in it, downloaded when it is not there yet. Set FIREFOX to another one to use.
import { execFileSync, spawn } from "node:child_process";
import { once } from "node:events";
import { mkdtemp, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { createInterface } from "node:readline";

import { Browser as Program, install } from "@puppeteer/browsers";

import { type Browser, eventually, type Page } from "./browser.ts";

const ID = "gukhanmun-lens@chann.dev";
const UUID = "5b0f2a39-6d0c-4a0e-9a51-3c1c6a1f7e57"; // Firefox would make up another one for each profile.
const SETTINGS = `moz-extension://${UUID}/options.html`;

const PREFERENCES = {
  "extensions.webextensions.uuids": JSON.stringify({ [ID]: UUID }),
  "network.dns.native-is-localhost": true,
};

type Context = { context: string; url: string; children: Context[] | null };

export async function launch(): Promise<Browser> {
  const cacheDir = join(import.meta.dirname, "../node_modules/.cache");
  const executable =
    process.env.FIREFOX ?? (await install({ browser: Program.FIREFOX, buildId: "stable_162.0.2", cacheDir })).executablePath;
  const profile = await mkdtemp(join(tmpdir(), "lens-firefox-"));
  const preferences = Object.entries(PREFERENCES).map((entry) => `user_pref(${entry.map((part) => JSON.stringify(part))});\n`);
  await writeFile(join(profile, "user.js"), preferences);
  const program = spawn(executable, ["--headless", "--no-remote", "--profile", profile, "--remote-debugging-port=0"], {
    stdio: ["ignore", "ignore", "pipe"],
    env: {
      ...process.env,
      // Firefox keeps some files for all profiles at home, which macOS reads from the second name.
      HOME: profile,
      CFFIXED_USER_HOME: profile,
      // Reaches the button, which is a part of Firefox and not of a page, and the pages that are not from the web.
      MOZ_REMOTE_ALLOW_SYSTEM_ACCESS: "1",
    },
  });
  const exit = once(program, "exit");
  let address = "";
  for await (const line of createInterface(program.stderr)) {
    address = line.match(/WebDriver BiDi listening on (.+)/)?.[1] ?? "";
    if (address) break;
  }
  program.stderr.resume();
  const send = await connect(`${address}/session`);
  await send("session.new", { capabilities: {} });
  const path = join(import.meta.dirname, "../dist/firefox");
  const installing = send("webExtension.install", { extensionData: { type: "path", path } });
  installing.catch(() => program.kill()); // Firefox would keep the failed test from ending.
  await installing;

  // Nothing outside can evaluate in the background script, but a page of the extension has the same APIs.
  const { run } = attach(await openTab(SETTINGS));
  // A press before the first run of the background script has no listener to go to.
  const started = () => run("chrome.action.getBadgeBackgroundColor({}).then((color) => color[0] === 0x55)");
  await eventually(started, "the background script has run");
  return { settings: SETTINGS, forbidden: "about:license", run, open, close };

  async function close() {
    await send("browser.close");
    await exit;
    // macOS adds the folders that every home has, such as Downloads, and lets nobody delete them.
    if (process.platform === "darwin") execFileSync("chmod", ["-RN", profile]);
    await rm(profile, { recursive: true, force: true, maxRetries: 5 });
  }

  async function openTab(address: string) {
    const { context }: Context = await send("browsingContext.create", { type: "tab" });
    await send("browsingContext.navigate", { context, url: address, wait: "complete" });
    return context;
  }

  function attach(context: string) {
    const run = async (expression: string) => {
      const options = { expression, awaitPromise: true, target: { context } };
      const { result, exceptionDetails } = await send("script.evaluate", options);
      if (exceptionDetails) throw new Error(exceptionDetails.text);
      return read(result);
    };
    // A page that is being replaced cannot answer.
    const until = (condition: string) => eventually(() => run(condition).catch(() => false), condition);
    return { run, until };
  }

  async function press() {
    const { contexts } = await send("browsingContext.getTree", { "moz:scope": "chrome" });
    await attach(contexts[0].context).run(`{
      const { ExtensionParent } = ChromeUtils.importESModule("resource://gre/modules/ExtensionParent.sys.mjs");
      const { extension } = WebExtensionPolicy.getByID("${ID}");
      ExtensionParent.apiManager.global.browserActionFor(extension).triggerAction(window);
    }`);
  }

  async function open(address: string): Promise<Page> {
    const context = await openTab(address);
    const badge = () =>
      run("chrome.tabs.query({ active: true }).then(([tab]) => chrome.action.getBadgeText({ tabId: tab.id }))");
    return {
      ...attach(context),
      badge,
      front: () => send("browsingContext.activate", { context }),
      // Every press changes the badge once the page has been told.
      press: async () => {
        const before = await badge();
        await press();
        await eventually(async () => (await badge()) !== before, "the badge changed");
      },
      go: (address) => send("browsingContext.navigate", { context, url: address, wait: "complete" }),
      move: (x, y) => {
        const actions = [{ type: "pointer", id: "mouse", actions: [{ type: "pointerMove", x, y }] }];
        return send("input.performActions", { context, actions });
      },
      frame: async (host) => {
        const { contexts } = await send("browsingContext.getTree", { root: context });
        return attach(contexts[0].children.find((frame: Context) => frame.url.includes(host)).context);
      },
      close: () => send("browsingContext.close", { context }),
    };
  }
}

/** A value that WebDriver BiDi describes, such as { type: "string", value: "한" }. */
function read({ type, value }: { type: string; value?: any }): any {
  if (type === "array") return value.map(read);
  if (type === "object") return Object.fromEntries(value.map(([key, value]: [string, any]) => [key, read(value)]));
  return value;
}

/** WebDriver BiDi over a web socket. */
async function connect(address: string) {
  const waiting = new Map<number, { resolve: (result: any) => void; reject: (error: Error) => void }>();
  let id = 0;
  const socket = new WebSocket(address);
  socket.addEventListener("message", ({ data }) => {
    const message = JSON.parse(data);
    const { resolve, reject } = waiting.get(message.id) ?? {};
    waiting.delete(message.id);
    if (message.type === "error") reject?.(new Error(message.message));
    else resolve?.(message.result);
  });
  await once(socket, "open");
  return (method: string, params = {}) =>
    new Promise<any>((resolve, reject) => {
      waiting.set(++id, { resolve, reject });
      socket.send(JSON.stringify({ id, method, params }));
    });
}
