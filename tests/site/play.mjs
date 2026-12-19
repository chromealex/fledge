// Loads /play of a built site (tools/site.py) in headless Chromium (Playwright) over a local HTTP server, runs
// examples there and prints what each printed, as JSON lines {name, mode, exit, out}. No downloads.
// Usage: node play.mjs PLAYWRIGHT_CORE CHROMIUM SITE_DIR CASES.json LENGTHS.json
// CASES: [{example: index, mode: "run"}]; LENGTHS: {name: [a program that just fits, one that is just too long]}
import { createServer } from "node:http";
import { readFile } from "node:fs/promises";
import { existsSync } from "node:fs";
import { join, extname } from "node:path";
import { pathToFileURL } from "node:url";

const [pw, chrome, dir, casesFile, lengthsFile] = process.argv.slice(2);
const lengths = JSON.parse(await readFile(lengthsFile, "utf8"));
const cases = JSON.parse(await readFile(casesFile, "utf8"));
const { chromium, webkit } = await import(pathToFileURL(join(pw, "index.mjs")).href);
const types = { ".html": "text/html", ".mjs": "text/javascript", ".js": "text/javascript", ".wasm": "application/wasm", ".json": "application/json", ".css": "text/css", ".svg": "image/svg+xml" };
const asked = [];
// instead of the playground: a module with a memory and a `_start` that calls itself without end
const loop = Buffer.from("0061736d01000000010401600000030201000503010001071302066d656d6f72790200065f737461727400000a0601040010000b", "hex");
let endless = false;
const server = createServer(async (req, res) => {
	const p = decodeURIComponent(new URL(req.url, "http://x").pathname);
	asked.push(p);
	try {
		const body = endless && p.endsWith(".wasm") ? loop : await readFile(join(dir, p.endsWith("/") ? p + "index.html" : p));
		res.writeHead(200, { "content-type": types[extname(p)] ?? "application/octet-stream", "cache-control": "no-store" });
		res.end(body);
	} catch {
		res.writeHead(404);
		res.end();
	}
});
await new Promise(r => server.listen(0, "127.0.0.1", r));
const T = 180000; // the machine may be busy
const launch = () => chromium.launch({ executablePath: chrome, headless: true, timeout: T });
const browser = await launch().catch(launch);
let code = 0;
// runs a program on a page of /play that is open
async function type(page, name, text) {
	await page.evaluate(t => { document.getElementById("code").value = t; document.getElementById("play").dataset.state = "idle"; }, text);
	await page.click("#run");
	await page.waitForFunction(() => ["done", "failed"].includes(document.getElementById("play").dataset.state), null, { timeout: T });
	const r = await page.evaluate(() => ({ exit: +document.getElementById("play").dataset.exit, out: document.getElementById("out").textContent, state: document.getElementById("play").dataset.state }));
	console.log(JSON.stringify({ name, ...r }));
}
async function open(browser) {
	const page = await browser.newPage();
	await page.goto(`http://127.0.0.1:${server.address().port}/play/index.html`, { timeout: T });
	await page.waitForFunction(() => document.getElementById("play").dataset.state === "idle", null, { timeout: T });
	return page;
}
// each on a new page: code that the engine has not compiled yet needs the most stack
async function longCode(browser, where) {
	for (const [name, [fits, over]] of Object.entries(lengths)) {
		const page = await open(browser);
		await type(page, `${name}: fits${where}`, fits);
		await type(page, `${name}: too long${where}`, over);
		await page.close();
	}
}
try {
	const page = await browser.newPage();
	const logs = [];
	page.on("pageerror", e => logs.push(`page error: ${e.message}`));
	page.on("console", m => m.type() === "error" && logs.push(`console: ${m.text()}`));
	// anything that is not this server: there must be none
	page.on("request", r => { if (!r.url().startsWith(`http://127.0.0.1:${server.address().port}/`)) logs.push(`request to ${r.url()}`); });
	await page.goto(`http://127.0.0.1:${server.address().port}/play/index.html`, { timeout: T });
	await page.waitForFunction(() => document.getElementById("play").dataset.state === "idle", null, { timeout: T });
	for (const c of cases) {
		await page.selectOption("#example", String(c.example));
		await page.evaluate(() => { document.getElementById("play").dataset.state = "idle"; });
		await page.click(`#${c.mode}`);
		await page.waitForFunction(() => ["done", "failed"].includes(document.getElementById("play").dataset.state), null, { timeout: T });
		const r = await page.evaluate(() => ({ exit: +document.getElementById("play").dataset.exit, out: document.getElementById("out").textContent, status: document.getElementById("status").textContent, state: document.getElementById("play").dataset.state }));
		console.log(JSON.stringify({ name: c.name, mode: c.mode, ...r }));
	}
	await longCode(browser, "");
	// Safari's engine has the smallest stack; only where Playwright has it already
	if (existsSync(webkit.executablePath())) {
		const b = await webkit.launch({ headless: true, timeout: T });
		await longCode(b, " (WebKit)");
		await b.close();
	}
	// a stack that is too small: a message, and the next program runs, in a new worker, as only that loads the wasm again
	const hello = 'fn main() {\n\tprint("Hello, world!")\n}\n';
	const full = await open(browser);
	endless = true;
	await type(full, "full stack", hello);
	endless = false;
	await type(full, "after a full stack", hello);
	await full.close();
	// /bench: the tabs by link and by key, a line switched off, and every chart without JavaScript
	if (existsSync(join(dir, "bench/index.html"))) {
		const at = `http://127.0.0.1:${server.address().port}/bench/index.html`;
		const open = p => p.evaluate(() => [...document.querySelectorAll(".panel")].filter(x => x.checkVisibility()).map(x => x.id).join());
		await page.goto(`${at}#memory`, { timeout: T });
		const byLink = await open(page);
		await page.focus("[role=tab][aria-selected=true]");
		await page.keyboard.press("ArrowRight");
		const byKey = `${await open(page)} ${new URL(page.url()).hash}`;
		const b = page.locator("#tokens .legend button[aria-pressed=true]").nth(1);
		const id = await b.getAttribute("data-id");
		await b.click();
		const off = await page.evaluate(i => getComputedStyle(document.querySelector(`#tokens .line[data-id="${i}"]`)).display !== "none", id);
		await page.focus("#tokens .scroll");
		await page.keyboard.press("ArrowRight");
		const tip = await page.locator("#tokens .tip").first().textContent();
		const plain = await (await browser.newContext({ javaScriptEnabled: false })).newPage();
		await plain.goto(at, { timeout: T });
		const all = (await Promise.all((await plain.locator(".panel").all()).map(x => x.isVisible()))).every(Boolean);
		const ok = byLink === "memory" && byKey === "tokens #tokens" && !off && tip.includes("Fledge") && all;
		console.log(JSON.stringify({ name: "bench", mode: "tabs", exit: ok ? 0 : 1, out: ok ? "" : JSON.stringify({ byLink, byKey, off, tip, all }), state: "done" }));
		if (!ok) code = 1;
	}
	if (logs.length) {
		console.log(JSON.stringify({ logs }));
		code = 1;
	}
} catch (e) {
	console.log(JSON.stringify({ error: e.message.split("\n")[0] }));
	code = 1;
} finally {
	await browser.close();
	server.close();
}
process.exit(code);
