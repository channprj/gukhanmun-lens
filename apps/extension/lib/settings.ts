/** Maps a domain to whether its pages turn on by themselves. */
export type Sites = Record<string, boolean>;

type Settings = { remember: boolean; toast: boolean; sites: Sites };

export const readSettings = () => browser.storage.local.get<Settings>({ remember: true, toast: true, sites: {} });

/** The closest entry decides, so blog.example.com may be off while example.com is on. */
export function isOn(sites: Sites, host: string) {
  for (let name = host; name; name = name.split(".").slice(1).join(".")) {
    if (Object.hasOwn(sites, name)) return sites[name];
  }
  return false;
}
