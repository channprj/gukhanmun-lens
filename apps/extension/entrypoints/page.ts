import { lens } from "../lib/lens";

// The button runs this on a page to learn whether the page is converted.
export default defineUnlistedScript(() => lens.active);
