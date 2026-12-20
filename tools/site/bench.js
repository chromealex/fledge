// /bench: tabs, lines on and off, highlight and tooltip for the charts that tools/site/bench_page.py drew.
const tabs = [...document.querySelectorAll(".tabs a")];
const panels = tabs.map(t => document.getElementById(t.hash.slice(1)));
document.querySelector(".tabs").setAttribute("role", "tablist");
tabs.forEach(t => t.setAttribute("role", "tab"));
panels.forEach((p, i) => { p.setAttribute("role", "tabpanel"); p.setAttribute("aria-labelledby", tabs[i].id); p.querySelector("h2").hidden = true; });

function pick(i, focus) {
	tabs.forEach((t, k) => { t.setAttribute("aria-selected", String(k === i)); t.tabIndex = k === i ? 0 : -1; });
	panels.forEach((p, k) => { p.hidden = k !== i; });
	if (focus) tabs[i].focus();
}
const go = (i, focus) => { history.replaceState(null, "", tabs[i].hash); pick(i, focus); };
// also #compilers-memory, the heading of a chart
const fromHash = () => {
	const h = location.hash.slice(1);
	const i = panels.findIndex(p => h && (p.id === h || p.contains(document.getElementById(h))));
	if (i >= 0 || !tabs.some(t => t.getAttribute("aria-selected") === "true")) pick(Math.max(i, 0));
	if (i >= 0 && h.includes("-")) {
		const target = document.getElementById(h);
		const suite = target?.closest(".suite-results");
		if (suite) suite.open = true;
		target?.scrollIntoView();
	}
};
tabs.forEach((t, i) => {
	t.addEventListener("click", e => { e.preventDefault(); go(i); });
	t.addEventListener("keydown", e => {
		const n = tabs.length, to = { ArrowRight: (i + 1) % n, ArrowLeft: (i + n - 1) % n, Home: 0, End: n - 1 }[e.key];
		if (to !== undefined) { e.preventDefault(); go(to, true); } else if (e.key === " ") { e.preventDefault(); go(i); }
	});
});
addEventListener("hashchange", fromHash);
fromHash();

for (const c of document.querySelectorAll("[data-chart]")) {
	const data = JSON.parse(c.querySelector("script").textContent);
	const area = c.querySelector(".area"), scroll = c.querySelector(".scroll"), tip = c.querySelector(".tip"), cross = c.querySelector(".cross");
	const line = new Map([...c.querySelectorAll(".line")].map(g => [g.dataset.id, g]));
	const off = new Set();
	const fledge = data.lines.find(l => l.id === data.base);
	let at = -1;

	function show(k) {
		at = k;
		if (k < 0) { tip.hidden = true; cross.setAttribute("visibility", "hidden"); return; }
		cross.setAttribute("visibility", "visible");
		cross.setAttribute("x1", data.x[k]);
		cross.setAttribute("x2", data.x[k]);
		const head = document.createElement("strong"), rows = document.createElement("div");
		head.textContent = [data.tests[k], data.dates[k], data.old[k] && "earlier Fledge build"].filter(Boolean).join(" · ");
		const on = data.lines.filter(l => !off.has(l.id) && l.v[k] !== null).sort((a, b) => a.v[k] - b.v[k]);
		for (const l of on) {
			const key = document.createElement("i"), val = document.createElement("b"), name = document.createElement("span"), ratio = document.createElement("em");
			key.className = l.css;
			val.textContent = l.text[k];
			name.textContent = l.name;
			const f = fledge?.v[k];
			ratio.textContent = l === fledge || !f ? "" : `${(l.v[k] / f).toPrecision(3).replace(/(\.\d*?)0+$/, "$1").replace(/\.$/, "")}× Fledge`;
			rows.append(key, val, name, ratio);
		}
		if (!on.length) rows.textContent = "not measured for these languages";
		tip.replaceChildren(head, rows);
		tip.hidden = false;
		const w = scroll.clientWidth, px = area.getBoundingClientRect().left - scroll.getBoundingClientRect().left + data.x[k];
		tip.style.left = `${Math.max(0, px + 14 + tip.offsetWidth > w ? Math.max(0, Math.min(px - 14, w) - tip.offsetWidth) : px + 14)}px`;
	}
	const near = e => {
		const px = e.clientX - area.getBoundingClientRect().left;
		show(data.x.reduce((b, v, i) => Math.abs(v - px) < Math.abs(data.x[b] - px) ? i : b, 0));
	};
	area.addEventListener("pointermove", near);
	area.addEventListener("pointerdown", near);
	area.addEventListener("pointerleave", e => { if (e.pointerType === "mouse") show(-1); });
	scroll.addEventListener("scroll", () => { if (document.activeElement !== scroll) show(-1); });
	scroll.addEventListener("blur", () => show(-1));
	scroll.addEventListener("keydown", e => {
		if (e.key === "Escape") return show(-1);
		const to = { ArrowRight: Math.min(at + 1, data.x.length - 1), ArrowLeft: Math.max(at - 1, 0), Home: 0, End: data.x.length - 1 }[e.key];
		if (to === undefined) return;
		e.preventDefault();
		scroll.scrollLeft = data.x[to] - scroll.clientWidth / 2;
		show(to);
	});

	const all = c.querySelector(".all"), sets = [];
	const label = () => { all.textContent = off.size ? "Show all" : "Show fewer"; };
	for (const b of c.querySelectorAll(".legend button[data-id]")) {
		const name = b.dataset.id, g = line.get(name);
		const set = on => { b.setAttribute("aria-pressed", String(on)); g.classList.toggle("off", !on); on ? off.delete(name) : off.add(name); label(); };
		sets.push(every => set(every || b.dataset.on === "1"));
		const hot = on => { on = on && !off.has(name); area.classList.toggle("focus", on); g.classList.toggle("hot", on); };
		b.disabled = false;
		set(b.dataset.on === "1");
		b.addEventListener("click", () => { hot(false); set(off.has(name)); hot(true); });
		for (const [ev, on] of [["pointerenter", true], ["focus", true], ["pointerleave", false], ["blur", false]]) b.addEventListener(ev, () => hot(on));
	}
	all.hidden = false;
	all.addEventListener("click", () => { const every = off.size > 0; sets.forEach(f => f(every)); });
}
