import type { Message } from "./message";

declare global {
  interface Document {
    readonly prerendering: boolean | undefined;
  }

  var gukhanmunLens: { readonly active: boolean; turn(on: boolean): void } | undefined;
}

/** Converts and restores the page. Scripts that run on a page later, or again, find the same one. */
export const lens = (globalThis.gukhanmunLens ??= (() => {
  const HANJA = /\p{Script=Han}/u;
  const KANA = /[\p{Script=Hiragana}\p{Script=Katakana}]/u;
  const HANGUL = /\p{Script=Hangul}/u;
  // A form submits the text of an option that has no value attribute.
  const SKIP = "script, style, noscript, textarea, option, [contenteditable], [translate=no], .notranslate";
  const BLOCK = "p, li, dt, dd, td, th, h1, h2, h3, h4, h5, h6, blockquote, figcaption, section, article, div, body";

  const STEP = 20; // text nodes

  const changed = new WeakMap<Text, { before: string; after: string }>(); // text node -> { before, after }
  let active = false;
  let told = false; // that the text of the page changed

  /** `japanese` remembers the answer for each block, which may hold thousands of text nodes. */
  function isForeign(node: Text, japanese: Map<Element | null, boolean>) {
    const element = node.parentElement!;
    // The language of the whole page is often set wrong, and pressing the button says the page is Korean.
    const marked = element.closest<HTMLElement>("[lang]");
    if (marked && marked !== document.documentElement && /^(ja|zh)\b/i.test(marked.lang)) return true;
    if (KANA.test(node.data)) return true;
    const block = element.closest(BLOCK);
    if (!japanese.has(block)) {
      const text = block?.textContent ?? "";
      japanese.set(block, KANA.test(text) && !HANGUL.test(text));
    }
    return japanese.get(block);
  }

  function textNodes(root: Node) {
    const walker = document.createTreeWalker(root, NodeFilter.SHOW_TEXT);
    const nodes = root.nodeType === Node.TEXT_NODE ? [root as Text] : [];
    while (walker.nextNode()) nodes.push(walker.currentNode as Text);
    return nodes;
  }

  function change(node: Text, after: string) {
    changed.set(node, { before: node.data, after });
    node.data = after;
    if (!told) browser.runtime.sendMessage<Message>("changed");
    told = true;
  }

  /**
   * Puts the hangul reading that the page gives for a word in place of its hanja. Some pages hide the reading, and it
   * is right where the dictionary is not. A ruby with any other reading, such as kana, stays as it is.
   */
  function showReading(ruby: Element) {
    let word: Text[] = [];
    for (const node of textNodes(ruby)) {
      const part = node.parentElement!.closest("rt, rp, ruby")!;
      if (part.localName === "ruby") word.push(node);
      if (part.localName !== "rt") continue;
      const reading = part.textContent;
      if (word.some((node) => HANJA.test(node.data)) && HANGUL.test(reading) && !HANJA.test(reading)) {
        const [first, ...rest] = [...word, ...textNodes(part)];
        change(first, reading);
        for (const node of rest) change(node, "");
      }
      word = [];
    }
  }

  async function convert(roots: Node[]) {
    const japanese = new Map<Element | null, boolean>();
    const nodes = [...new Set(roots.flatMap(textNodes))].filter(
      (node) =>
        HANJA.test(node.data) &&
        node.data !== changed.get(node)?.after &&
        node.parentElement &&
        !node.parentElement.closest(SKIP) &&
        !isForeign(node, japanese),
    );
    const ruby = (node: Text) => node.parentElement!.closest("ruby");
    new Set(nodes.map(ruby).filter((ruby) => ruby !== null)).forEach(showReading);
    const plain = nodes.filter((node) => !ruby(node));
    // Text without spaces takes about 0.3 ms per character, so a long page changes step by step from the top.
    for (let i = 0; i < plain.length; i += STEP) {
      const step = replace(plain.slice(i, i + STEP));
      // The first reply means the dictionary is loaded. Waiting for every reply makes a page take six times as long.
      if (i === 0) await step;
    }
  }

  async function replace(nodes: Text[]) {
    const before = nodes.map((node) => node.data);
    const after = await browser.runtime.sendMessage<Message, string[] | null>(before);
    if (!after || !active) return;
    nodes.forEach((node, i) => {
      // The page may have changed the text while it was being converted.
      if (node.data !== before[i] || after[i] === before[i]) return;
      change(node, after[i]);
    });
  }

  const observer = new MutationObserver((records) =>
    convert(records.flatMap((record) => (record.type === "characterData" ? record.target : [...record.addedNodes]))),
  );

  function report() {
    if (window === top) browser.runtime.sendMessage<Message>(active ? "on" : "off");
  }

  if (window === top) {
    // The badge is gone when the back button brings the page back.
    addEventListener("pageshow", (event) => event.persisted && report());
    addEventListener("pagehide", () => active && browser.runtime.sendMessage<Message>("left"));
  }

  return {
    get active() {
      return active;
    },
    turn(on: boolean) {
      if (on === active) return;
      active = on;
      report();
      if (active) {
        told = false;
        observer.observe(document.body, { childList: true, characterData: true, subtree: true });
        convert([document.body]);
      } else {
        observer.disconnect();
        document.querySelector("gukhanmun-lens-toast:not([inert])")?.dispatchEvent(new Event("leave"));
        for (const node of textNodes(document.body)) {
          const text = changed.get(node);
          if (text && node.data === text.after) node.data = text.before;
        }
      }
    },
  };
})());
