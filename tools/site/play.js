// The playground page (tools/site.py writes play/index.html): an editor, the examples, and a Web Worker
// (worker.js) that runs the Fledge interpreter built for wasm32 (tools/play). Nothing leaves the browser: the code
// is kept in sessionStorage, a shared link carries it in the part after #.
const box = document.getElementById("play");
const code = document.getElementById("code");
const out = document.getElementById("out");
const status = document.getElementById("status");
const pick = document.getElementById("example");
const buttons = ["run", "test", "check", "fmt"].map(id => document.getElementById(id));
const stop = document.getElementById("stop");
const wasm = box.dataset.wasm;
const LIMIT = 1 << 20; // characters of output shown

let examples = [];
let worker = null, busy = false, shown = 0, started = 0, loaded = false;

const say = (text, state) => {
	status.textContent = text;
	box.dataset.state = state;
};
function append(text, err) {
	if (shown >= LIMIT) return;
	if (shown + text.length > LIMIT) text = text.slice(0, LIMIT - shown) + "\n[output cut at 1 MB]\n";
	shown += text.length;
	if (err) {
		const s = document.createElement("span");
		s.className = "err";
		s.textContent = text;
		out.appendChild(s);
	} else out.appendChild(document.createTextNode(text));
}
// JSON of check and of errors: indented, one item per line
function pretty(text) {
	try {
		return JSON.stringify(JSON.parse(text), null, 2) + "\n";
	} catch {
		return text;
	}
}

function start() {
	worker = new Worker(new URL("worker.js", import.meta.url), { type: "module" });
	worker.onmessage = ({ data }) => {
		if (data.kind === "ready") {
			loaded = true;
			say("Running…", "running");
		} else if (data.kind === "out") collected.out += data.text;
		else if (data.kind === "err") collected.err += data.text;
		else if (data.kind === "done") finish(data.exit, data.ms);
		else if (data.kind === "full") {
			// how much fits differs between browsers, and between two runs; the next try gets a new worker
			worker.terminate();
			worker = null;
			loaded = false;
			append(collected.out);
			append(collected.err.replace(/wasm trap: .*\n?$/, ""), true);
			append("The stack of this browser is too small for this program: an expression, an `else if` chain or nested code is too long for it. Split it into variables and functions, or run it with the installed compiler.\n", true);
			done("Stopped: the browser's stack is full", "failed");
		}
		else if (data.kind === "fail") {
			append(data.text + "\n", true);
			done(`Failed: ${data.text}`, "failed");
		}
	};
	worker.onerror = e => {
		append(`${e.message || "the worker failed"}\n`, true);
		done("Failed", "failed");
	};
}
let collected = { out: "", err: "", mode: "" };

function finish(exit, ms) {
	const { mode } = collected;
	if (mode === "fmt" && exit === 0) {
		code.value = collected.out;
		save();
		append("Formatted.\n");
	} else {
		const json = mode === "check" || mode === "test" || collected.out.startsWith('{"ok":false');
		append(json ? pretty(collected.out) : collected.out);
		if (collected.err) append(collected.err.startsWith("{") ? pretty(collected.err) : collected.err, true);
	}
	if (!collected.out && !collected.err && mode === "run") append("(no output)\n");
	done(`Exit code ${exit} · ${ms < 1000 ? Math.round(ms) + " ms" : (ms / 1000).toFixed(2) + " s"}`, "done");
	box.dataset.exit = exit;
}
function done(text, state) {
	busy = false;
	buttons.forEach(b => (b.disabled = false));
	stop.hidden = true;
	say(text, state);
}

function go(mode) {
	if (busy || !wasm) return;
	if (!worker) start();
	busy = true;
	buttons.forEach(b => (b.disabled = true));
	stop.hidden = false;
	out.textContent = "";
	shown = 0;
	collected = { out: "", err: "", mode };
	started = performance.now();
	say(loaded ? "Running…" : "Loading the interpreter…", "running");
	worker.postMessage({ mode, code: code.value, url: new URL(wasm, location.href).href });
}
stop.addEventListener("click", () => {
	worker?.terminate();
	worker = null;
	loaded = false;
	append(collected.out);
	append("\nStopped.\n", true);
	done(`Stopped after ${((performance.now() - started) / 1000).toFixed(1)} s`, "stopped");
});
buttons.forEach(b => b.addEventListener("click", () => go(b.id)));

const save = () => sessionStorage.setItem("fledge-play", code.value);
function load(k) {
	const e = examples[k];
	if (!e) return;
	code.value = e.code;
	save();
	out.textContent = "";
	say(e.mode === "test" ? "This example has tests and no main: press Test." : "", "idle");
}
pick.addEventListener("change", () => load(+pick.value));
code.addEventListener("input", save);
code.addEventListener("keydown", e => {
	if (e.key === "Tab" && !e.shiftKey && !e.ctrlKey && !e.metaKey && !e.altKey) {
		// a tab, as `fledge fmt` indents; Esc then Tab leaves the editor
		if (code.dataset.esc === "1") return;
		e.preventDefault();
		code.setRangeText("\t", code.selectionStart, code.selectionEnd, "end");
		save();
	} else if (e.key === "Enter" && (e.ctrlKey || e.metaKey)) {
		e.preventDefault();
		go(e.shiftKey ? "test" : "run");
	}
	code.dataset.esc = e.key === "Escape" ? "1" : "";
});

async function init() {
	if (!wasm) {
		buttons.forEach(b => (b.disabled = true));
		say("The interpreter was not built for this copy of the site (tools/play/build.sh).", "unavailable");
	}
	examples = await (await fetch("examples.json")).json();
	const hash = new URLSearchParams(location.hash.slice(1));
	const shared = hash.get("code");
	if (shared !== null) {
		code.value = shared;
		save();
	} else if (hash.has("example")) {
		pick.value = hash.get("example");
		load(+pick.value);
	} else {
		const kept = sessionStorage.getItem("fledge-play");
		if (kept) code.value = kept;
		else load(0);
	}
	if (wasm) say("Ready. Ctrl+Enter runs, Ctrl+Shift+Enter tests.", "idle");
}
init();
