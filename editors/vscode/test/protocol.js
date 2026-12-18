// Talks to `fledge lsp` with the JSON-RPC library that the extension uses (vscode-languageclient's own),
// so framing and messages are checked against it. Usage: node test/protocol.js FLEDGE DIR
const cp = require("child_process");
const fs = require("fs");
const path = require("path");
const rpc = require("vscode-jsonrpc/node");

const [fledge, dir] = process.argv.slice(2);
const file = path.join(dir, "p.fdg");
const text = "fn twice(n: int) -> int {\n\treturn n * 2\n}\n\nfn main() {\n\tprint(twise(2))\n}\n";
fs.writeFileSync(file, text);
const uri = "file://" + file;

const proc = cp.spawn(fledge, ["lsp"]);
const conn = rpc.createMessageConnection(new rpc.StreamMessageReader(proc.stdout), new rpc.StreamMessageWriter(proc.stdin));
let failed = false;
const fail = (m) => {
  console.log("FAIL vscode-jsonrpc: " + m);
  failed = true;
};
const diags = new Promise((resolve) => conn.onNotification("textDocument/publishDiagnostics", (p) => resolve(p)));
conn.listen();

(async () => {
  const init = await conn.sendRequest("initialize", { processId: process.pid, rootUri: "file://" + dir, capabilities: {} });
  if (!init.capabilities.hoverProvider) fail("no hover capability");
  conn.sendNotification("initialized", {});
  conn.sendNotification("textDocument/didOpen", { textDocument: { uri, languageId: "fledge", version: 1, text } });
  const d = await diags;
  if (d.diagnostics.length !== 1 || d.diagnostics[0].code !== "FDG0005") fail("diagnostics " + JSON.stringify(d));
  const h = await conn.sendRequest("textDocument/hover", { textDocument: { uri }, position: { line: 1, character: 9 } });
  if (!h || !h.contents.value.includes("n: int")) fail("hover " + JSON.stringify(h));
  const acts = await conn.sendRequest("textDocument/codeAction", {
    textDocument: { uri },
    range: d.diagnostics[0].range,
    context: { diagnostics: d.diagnostics, only: ["quickfix"] },
  });
  if (acts.length !== 1 || acts[0].edit.changes[uri][0].newText !== "twice") fail("code action " + JSON.stringify(acts));
  const f = await conn.sendRequest("textDocument/formatting", { textDocument: { uri }, options: { tabSize: 4, insertSpaces: false } });
  if (!Array.isArray(f) || f.length !== 0) fail("formatting " + JSON.stringify(f));
  await conn.sendRequest("shutdown");
  conn.sendNotification("exit");
  const code = await new Promise((r) => proc.on("exit", r));
  if (code !== 0) fail("exit code " + code);
  if (!failed) console.log("vscode-jsonrpc tests passed");
  process.exit(failed ? 1 : 0);
})().catch((e) => {
  fail(String(e));
  process.exit(1);
});
setTimeout(() => {
  fail("timeout");
  process.exit(1);
}, 20000);
