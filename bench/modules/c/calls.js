// Call overhead of C functions through bun:ffi (Bun only; Node.js has no FFI): `bun calls.js LIB add N`
import { dlopen } from "bun:ffi";

const [lib, what, count] = process.argv.slice(2);
const { symbols: c } = dlopen(lib, {
  add: { args: ["i64_fast", "i64_fast"], returns: "i64_fast" },
  text_len: { args: ["ptr"], returns: "i64_fast" },
});
const n = Number(count);
let s = 0;
if (what === "add") {
  for (let i = 0; i < n; i++) s = c.add(s, i);
} else {
  const t = "hello, fledge";
  for (let i = 0; i < n; i++) s += c.text_len(Buffer.from(t + "\0"));
}
console.log(String(s));
