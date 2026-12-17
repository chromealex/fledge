// terminal workloads in JavaScript with ANSI codes in template strings; see term.fdg.
const CODE = /\x1b\[[0-?]*[ -/]*[@-~]/g;
const [work, n] = [process.argv[2], +process.argv[3]];
let total = 0;
for (let i = 0; i < n; i++) {
  if (work === "style") {
    const s = `\x1b[32m\x1b[1mitem ${i}\x1b[0m\x1b[0m \x1b[44m${i}\x1b[0m`;
    total += s.replace(CODE, "").length;
  } else {
    const part = n > 0 ? Math.min(i / n, 1) : 0, full = Math.trunc(part * 40);
    total += `[${"=".repeat(full)}${" ".repeat(40 - full)}] ${String(Math.trunc(part * 100)).padStart(3)}%`.length;
  }
}
console.log(String(total));
