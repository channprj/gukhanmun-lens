import assert from "node:assert/strict";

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
