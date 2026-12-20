// Runs DIR/PROG.mjs (fledge build --target wasm32-browser) in a headless Chromium and prints what it printed. The page
// sends its output back when the program says `done`, `no WebGPU` or `error`, so nothing but node and the browser is
// needed. Usage: node browser.mjs CHROMIUM DIR PROG [chromium option...]
import { createServer } from "node:http";
import { readFile, mkdtemp, rm } from "node:fs/promises";
import { spawn } from "node:child_process";
import { tmpdir } from "node:os";
import { join, extname } from "node:path";

const [chrome, dir, prog, ...options] = process.argv.slice(2);
const page = `<!doctype html><meta charset="utf-8"><canvas id="gl"></canvas><script type="module">
let text = "", sent = false;
const send = () => { if (!sent) { sent = true; fetch("/result", { method: "POST", body: text }); } };
const put = t => { text += t; if (/^(done|no WebGPU|error)/m.test(text)) send(); };
addEventListener("error", e => put("\\nerror: " + e.message + "\\n"));
addEventListener("unhandledrejection", e => put("\\nerror: " + e.reason + "\\n"));
const { start } = await import("./${prog}.mjs");
await start([], { stdout: put, stderr: put });
</script>`;
const types = { ".mjs": "text/javascript", ".js": "text/javascript", ".wasm": "application/wasm" };
const result = Promise.withResolvers();
const server = createServer(async (req, res) => {
	const path = new URL(req.url, "http://x").pathname;
	if (req.method === "POST") {
		const parts = [];
		for await (const p of req) parts.push(p);
		res.end();
		result.resolve(Buffer.concat(parts).toString());
	} else if (path === "/") {
		res.writeHead(200, { "content-type": "text/html" }).end(page);
	} else {
		const body = await readFile(join(dir, path)).catch(() => null);
		res.writeHead(body ? 200 : 404, { "content-type": types[extname(path)] ?? "text/plain" }).end(body);
	}
});
await new Promise(r => server.listen(0, "127.0.0.1", r));
const profile = await mkdtemp(join(tmpdir(), "fledge-scene-"));
const child = spawn(chrome, ["--headless", "--no-first-run", "--disable-extensions", "--use-mock-keychain", "--password-store=basic", `--user-data-dir=${profile}`, ...options, `http://127.0.0.1:${server.address().port}/`], { stdio: ["ignore", "ignore", "pipe"] });
let log = "";
child.stderr.on("data", d => (log = (log + d).slice(-3000)));
child.on("error", e => result.resolve(`error: ${e.message}`));
const gone = new Promise(r => child.on("close", r));
child.on("exit", code => result.resolve(`error: the browser ended with ${code}\n${log}`));
// generous: the machine may be busy with many builds
setTimeout(() => result.resolve(`error: no answer from the page\n${log}`), 180000).unref();
process.stdout.write((await result.promise) + "\n");
child.kill();
await gone;
server.close();
server.closeAllConnections();
await rm(profile, { recursive: true, force: true, maxRetries: 5 }).catch(() => {});
