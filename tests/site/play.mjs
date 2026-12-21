// Loads /play of a built site (tools/site.py) in headless Chromium (Playwright) over a local HTTP server, runs
// examples there and prints what each printed, as JSON lines {name, mode, exit, out}. No downloads.
// Usage: node play.mjs PLAYWRIGHT_CORE CHROMIUM SITE_DIR CASES.json   (CASES: [{example: index, mode: "run"}])
import { createServer } from "node:http";
import { readFile } from "node:fs/promises";
import { existsSync } from "node:fs";
import { join, extname } from "node:path";
import { pathToFileURL } from "node:url";

const [pw, chrome, dir, casesFile] = process.argv.slice(2);
const cases = JSON.parse(await readFile(casesFile, "utf8"));
const { chromium } = await import(pathToFileURL(join(pw, "index.mjs")).href);
const types = { ".html": "text/html", ".mjs": "text/javascript", ".js": "text/javascript", ".wasm": "application/wasm", ".json": "application/json", ".css": "text/css", ".svg": "image/svg+xml" };
const asked = [];
const server = createServer(async (req, res) => {
	const p = decodeURIComponent(new URL(req.url, "http://x").pathname);
	asked.push(p);
	try {
		const body = await readFile(join(dir, p.endsWith("/") ? p + "index.html" : p));
		res.writeHead(200, { "content-type": types[extname(p)] ?? "application/octet-stream" });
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
try {
	const page = await browser.newPage();
	const logs = [];
	page.on("pageerror", e => logs.push(`page error: ${e.message}`));
	page.on("console", m => m.type() === "error" && logs.push(`console: ${m.text()}`));
	// anything that is not this server: there must be none
	page.on("request", r => { if (!r.url().startsWith(`http://127.0.0.1:${server.address().port}/`)) logs.push(`request to ${r.url()}`); });
	await page.goto(`http://127.0.0.1:${server.address().port}/play/index.html`, { timeout: T });
	await page.waitForFunction(() => document.getElementById("play").dataset.state === "idle", null, { timeout: T });
	const wasmRequests = () => asked.filter(p => p === "/play/fledge-play.wasm").length;
	if (wasmRequests()) throw new Error("Playground fetched WebAssembly before the first action");
	for (const c of cases) {
		await page.selectOption("#example", String(c.example));
		await page.evaluate(() => { document.getElementById("play").dataset.state = "idle"; });
		await page.click(`#${c.mode}`);
		await page.waitForFunction(() => ["done", "failed"].includes(document.getElementById("play").dataset.state), null, { timeout: T });
		const r = await page.evaluate(() => ({ exit: +document.getElementById("play").dataset.exit, out: document.getElementById("out").textContent, status: document.getElementById("status").textContent, state: document.getElementById("play").dataset.state }));
		if (wasmRequests() !== 1) throw new Error("Expected one WebAssembly download across playground actions");
		console.log(JSON.stringify({ name: c.name, mode: c.mode, ...r }));
	}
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
		await page.locator("#tab-channels").click();
		const channelPlots = page.locator("#channels .chart[data-chart]");
		const channels = await open(page) === "channels" && await channelPlots.count() === 3
			&& await page.locator('#channels [data-chart="rtt-p99"]').count() === 1
			&& await page.locator("#channels #rtt-cpu-ms tbody tr").evaluateAll(rows => {
				const times = rows.map(row => Array.from(row.querySelectorAll("td"), cell => Number(cell.textContent)));
				return times.length === 6 && times.every(([low, median, high], i) =>
					low > 0 && low <= median && median <= high && (!i || times[i - 1][1] <= median));
			})
			&& await channelPlots.evaluateAll(plots => plots.every(plot =>
				["fledge", "fledge-fast", "go", "rust", "c", "cpp"].every(id =>
					plot.querySelector(`.legend button[data-id="${id}"][aria-pressed=true]`)
					&& plot.querySelector(`.line[data-id="${id}"]`))));
		await page.locator("#tab-public").click();
		const groups = page.locator("#public .suite-results");
		const suites = await open(page) === "public" && await groups.count() === 9;
		await groups.first().locator(":scope > summary").click();
		const first = await groups.first().locator(".plot").first().isVisible();
		await page.goto(at.split("#")[0] + "#public-kostya-compiled-time");
		const spread = page.locator('[data-chart="public-kostya-compiled-time"] .repeat-times');
		await spread.locator("summary").click();
		const repeats = await spread.locator("table").isVisible() && await spread.locator("tbody").count() > 0
			&& await spread.locator("tbody").evaluateAll(groups => groups.every(group => {
				const rows = [...group.querySelectorAll("tr")].slice(1);
				let last = 0;
				return rows.length > 0 && rows.every(row => {
					const [runs, low, median, high] = [...row.cells].slice(1).map(cell => Number(cell.textContent.replaceAll(",", "")));
					const ordered = runs > 0 && low <= median && median <= high && last <= median;
					last = median;
					return ordered;
				});
			}));
		let inputs = true;
		const cpuCharts = page.locator('#public [data-chart$="-process"]');
		for (const section of await cpuCharts.all()) {
			const id = await section.getAttribute("data-chart");
			await page.goto(at.split("#")[0] + "#" + id);
			await section.locator(".plot").waitFor({ state: "visible", timeout: T });
			await section.locator('button[data-id="fledge"]').waitFor({ state: "visible", timeout: T });
			await section.locator(".scroll").press("Home");
			const datum = await section.locator("script").evaluate(el => JSON.parse(el.textContent));
			const header = await section.locator(".tip strong").textContent();
			const fits = await section.locator(".area").evaluate(svg => {
				const bounds = svg.getBoundingClientRect();
				const label = svg.querySelector(".xaxis text").getBoundingClientRect();
				return label.left >= bounds.left && label.bottom <= bounds.bottom;
			});
			inputs &&= fits && !!datum.dates[0] && header === datum.tests[0] + " · " + datum.dates[0];
		}
		await page.goto(at.split("#")[0] + "#public-hanabi-interp-memory");
		await page.waitForSelector("#public-hanabi-interp-memory", { timeout: T });
		const linked = await open(page) === "public";
		const plain = await (await browser.newContext({ javaScriptEnabled: false })).newPage();
		await plain.goto(at, { timeout: T });
		const all = (await Promise.all((await plain.locator(".panel").all()).map(x => x.isVisible()))).every(Boolean);
		const ok = suites && first && repeats && inputs && linked && channels && byLink === "memory" && byKey === "tokens #tokens" && !off && tip.includes("Fledge") && all;
		console.log(JSON.stringify({ name: "bench", mode: "tabs", exit: ok ? 0 : 1, out: ok ? "" : JSON.stringify({ byLink, byKey, off, tip, all, channels, suites, first, repeats, inputs, linked }), state: "done" }));
		if (!ok) code = 1;
	}
	// on a phone no page is wider than the screen
	const phone = await browser.newPage({ viewport: { width: 375, height: 800 } });
	const wide = [];
	for (const u of ["index.html", "docs/index.html", "docs/spec.html", "docs/packages.html", "docs/concurrency.html", "docs/stability.html", "docs/modules/http.html", "docs/codes/index.html", "play/index.html", "bench/index.html", "benchmarks/index.html"]) {
		if (!existsSync(join(dir, u))) continue;
		await phone.goto(`http://127.0.0.1:${server.address().port}/${u}`, { timeout: T });
		const w = await phone.evaluate(() => document.documentElement.scrollWidth);
		if (w > 375) wide.push(`${u} ${w}`);
	}
	console.log(JSON.stringify({ name: "phone", mode: "width", exit: wide.length ? 1 : 0, out: wide.join(", "), state: "done" }));
	if (wide.length) code = 1;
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
