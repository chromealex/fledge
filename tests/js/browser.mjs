// Opens DIR/index.html?p=PROG in headless Chromium (Playwright) over a local HTTP server, waits until the program
// prints "done" or an error, and prints its output. Usage: node browser.mjs PLAYWRIGHT_CORE CHROMIUM DIR PROG
import { createServer } from "node:http";
import { readFile } from "node:fs/promises";
import { join, extname } from "node:path";
import { pathToFileURL } from "node:url";

const [pw, chrome, dir, prog] = process.argv.slice(2);
const { chromium } = await import(pathToFileURL(join(pw, "index.mjs")).href);
const types = { ".html": "text/html", ".mjs": "text/javascript", ".js": "text/javascript", ".wasm": "application/wasm" };
const server = createServer(async (req, res) => {
	const path = join(dir, decodeURIComponent(new URL(req.url, "http://x").pathname));
	try {
		const body = await readFile(path);
		res.writeHead(200, { "content-type": types[extname(path)] ?? "text/plain" });
		res.end(body);
	} catch {
		res.writeHead(404);
		res.end();
	}
});
await new Promise(r => server.listen(0, "127.0.0.1", r));
// generous times: the test machine may be busy with many builds at once
const T = 180000;
// macOS: the GPU; elsewhere the software renderers of Chromium, for runners without one
const gpu = process.platform === "darwin" ? ["--use-angle=metal"] : ["--use-angle=swiftshader", "--enable-unsafe-swiftshader", "--use-webgpu-adapter=swiftshader", "--enable-features=Vulkan"];
const launch = () => chromium.launch({ executablePath: chrome, headless: true, timeout: T, args: ["--enable-unsafe-webgpu", "--ignore-gpu-blocklist", ...gpu] });
const browser = await launch().catch(launch);
let code = 0;
try {
	const page = await browser.newPage();
	const logs = [];
	page.on("console", m => logs.push(`console: ${m.text()}`));
	page.on("pageerror", e => logs.push(`page error: ${e.message}`));
	await page.goto(`http://127.0.0.1:${server.address().port}/index.html?p=${prog}`, { timeout: T });
	try {
		await page.waitForFunction(() => /^(done|no WebGPU|error|shader|link)/m.test(document.getElementById("out").textContent), null, { timeout: T });
	} catch {
		code = 1;
	}
	process.stdout.write(await page.evaluate(() => document.getElementById("out").textContent));
	if (code || logs.length) process.stdout.write(logs.join("\n") + "\n");
} catch (e) {
	console.log(`browser.mjs: ${e.message.split("\n")[0]}`);
	code = 1;
} finally {
	await browser.close();
	server.close();
}
process.exit(code);
