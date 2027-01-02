import type { Message } from "../lib/message";
import { showToast } from "../lib/toast";

export default defineUnlistedScript(() => showToast(() => browser.runtime.sendMessage<Message>("toggle")));
