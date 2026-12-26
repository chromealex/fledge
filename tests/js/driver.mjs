// Runs interop.wasm through its glue and calls its exports; prints all output at the end, in order.
import { start } from "./interop.mjs";
import { stored } from "./interop.js";
let text = "";
const { code, exports: x } = await start([], { stdout: t => (text += t), stderr: t => (text += t) });
text += `exit ${code}\n`;
await new Promise(r => setTimeout(r, 20)); // promise callbacks
text += `${x.square(7)} ${x.shout("hey")} ${x.total([1, 2, 3.5])} ${x.fledge_len("héllo")} ${x.name_of({ name: "obj" })}\n`;
text += `${x.top()}\n`;
stored(5);
stored(6);
process.stdout.write(text);
