/** What a page sends to the background: its new state, a request, or texts to convert. Only the texts get a reply. */
export type Message = "on" | "off" | "changed" | "toggle" | "left" | string[];
