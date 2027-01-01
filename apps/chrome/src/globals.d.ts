// Chrome runs content.ts, auto.ts, and toast.ts as plain scripts, which cannot import. They share these names instead.

/** What a page sends to the worker: its new state, a request, or texts to convert. Only the texts get a reply. */
type Message = "on" | "off" | "changed" | "toggle" | "left" | string[];

/** What content.ts leaves on a page. */
declare var gukhanmunLens: { readonly active: boolean; turn(on: boolean): void };

interface Document {
  readonly prerendering: boolean;
}
