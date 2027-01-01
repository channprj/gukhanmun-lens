/** `sites` maps a domain to whether its pages turn on by themselves. */
export const readSettings = () => chrome.storage.local.get({ remember: true, toast: true, sites: {} });

/** The closest entry decides, so blog.example.com may be off while example.com is on. */
export function isOn(sites, host) {
  for (let name = host; name; name = name.split(".").slice(1).join(".")) {
    if (Object.hasOwn(sites, name)) return sites[name];
  }
  return false;
}
