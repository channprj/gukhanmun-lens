import assert from "node:assert/strict";
import type { ChildProcess } from "node:child_process";

/** A browser with a new profile and the extension in it. */
export type Browser = {
  /** The address of the settings page. */
  settings: string;
  /** The address of a page that no extension may change. */
  forbidden: string;
  /** Evaluates where the extension's APIs are. */
  run(expression: string): Promise<any>;
  open(address: string): Promise<Page>;
  close(): Promise<void>;
};

export type Page = {
  run(expression: string): Promise<any>;
  until(condition: string): Promise<void>;
  /** Loads an address, or the same one again. */
  go(address: string): Promise<void>;
  /** Brings the tab to the front. */
  front(): Promise<unknown>;
  /** Presses the button of the extension in the toolbar while the tab is in front. */
  press(): Promise<void>;
  /** The text on the button. */
  badge(): Promise<string>;
  /** Moves the pointer. */
  move(x: number, y: number): Promise<unknown>;
  /** The frame from `host` in the page. */
  frame(host: string): Promise<Pick<Page, "run" | "until">>;
  close(): Promise<unknown>;
};

export async function eventually(check: () => Promise<boolean>, condition: string) {
  for (let i = 0; i < 400; i++) {
    if (await check()) return;
    await new Promise((resolve) => setTimeout(resolve, 50));
  }
  assert.fail(`never true: ${condition}`);
}

/** Numbers the commands for a browser and hands each answer to the one who asked. */
export function commands(program: ChildProcess, write: (command: object) => void) {
  const waiting = new Map<number, { resolve: (result: any) => void; reject: (error: Error) => void }>();
  let id = 0;
  let gone = false;
  // Nothing else would end a test that waits for a browser that crashed.
  program.once("exit", () => {
    gone = true;
    for (const { reject } of waiting.values()) reject(new Error("the browser is gone"));
  });
  const send = (command: object) =>
    new Promise<any>((resolve, reject) => {
      if (gone) return reject(new Error("the browser is gone"));
      waiting.set(++id, { resolve, reject });
      write({ id, ...command });
    });
  const answer = (id: number, result: unknown, error?: string) => {
    const { resolve, reject } = waiting.get(id) ?? {};
    waiting.delete(id);
    if (error === undefined) resolve?.(result);
    else reject?.(new Error(error));
  };
  return { send, answer };
}
