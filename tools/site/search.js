// Search of the Fledge website (tools/site.py): docs/search.json, made when the site is built, searched here.
// No service: the index is a file of this site. "/" focuses the box, arrows move, Enter opens.
(() => {
	const root = document.body.dataset.root || "";
	const box = document.getElementById("q");
	const list = document.getElementById("results");
	let index = null, loading = null, sel = -1, found = [];

	const load = () => loading ??= fetch(root + "docs/search.json").then(r => r.json()).then(d => {
		index = d.map(e => ({ ...e, tl: e.t.toLowerCase(), dl: (e.d || "").toLowerCase() }));
		return index;
	});
	const norm = s => s.toLowerCase().trim();
	// higher is better: exact title, title prefix, word in title, words in the text
	function score(e, q, words) {
		let s = 0;
		if (e.tl === q) s += 100;
		else if (e.tl.startsWith(q)) s += 60;
		else if (e.tl.includes(q)) s += 40;
		for (const w of words) {
			if (e.tl.includes(w)) s += 12;
			else if (e.dl.includes(w)) s += 4;
			else return 0;
		}
		if (/^FDG\d/i.test(q) && e.tl.startsWith(q)) s += 50;
		if (e.k === "module" || e.k === "reference") s += 3;
		return s - e.t.length / 100;
	}
	function search(q) {
		q = norm(q);
		if (!q || !index) return [];
		const words = q.split(/\s+/).filter(Boolean);
		return index.map(e => [score(e, q, words), e]).filter(x => x[0] > 0).sort((a, b) => b[0] - a[0]).slice(0, 30).map(x => x[1]);
	}
	const esc = s => s.replace(/[&<>"]/g, c => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" })[c]);
	const item = (e, i) => `<a href="${root}${e.u}" role="option" id="r${i}"${i === sel ? ' aria-selected="true"' : ""}>${esc(e.t)}<span class="k">${esc(e.k)}</span></a>`;

	function show() {
		if (!box.value.trim()) { list.hidden = true; return; }
		found = search(box.value).slice(0, 12);
		list.innerHTML = found.length ? found.map(item).join("") : `<div class="none">Nothing found</div>`;
		list.hidden = false;
		box.setAttribute("aria-activedescendant", sel >= 0 ? `r${sel}` : "");
	}
	if (box && list) {
		box.setAttribute("role", "combobox");
		box.setAttribute("aria-expanded", "false");
		box.addEventListener("focus", load);
		box.addEventListener("input", async () => { sel = -1; await load(); show(); box.setAttribute("aria-expanded", String(!list.hidden)); });
		box.addEventListener("keydown", e => {
			if (e.key === "ArrowDown" || e.key === "ArrowUp") {
				if (!found.length) return;
				e.preventDefault();
				sel = (sel + (e.key === "ArrowDown" ? 1 : found.length - 1)) % found.length;
				show();
			} else if (e.key === "Enter" && found.length) {
				e.preventDefault();
				location.href = root + found[Math.max(sel, 0)].u;
			} else if (e.key === "Escape") {
				list.hidden = true;
				box.blur();
			}
		});
		document.addEventListener("click", e => { if (!e.target.closest("form.search")) list.hidden = true; });
		document.addEventListener("keydown", e => {
			if (e.key === "/" && !/^(INPUT|TEXTAREA|SELECT)$/.test(document.activeElement?.tagName)) { e.preventDefault(); box.focus(); }
		});
	}
	// docs/search.html?q=...: the results on the page
	const page = document.getElementById("search-page");
	if (page) {
		const q = new URLSearchParams(location.search).get("q") || "";
		if (box) box.value = q;
		load().then(() => {
			const r = search(q);
			document.getElementById("search-status").textContent = q ? `${r.length} result${r.length === 1 ? "" : "s"} for “${q}”` : "Type in the box at the top.";
			page.innerHTML = r.map(e => `<li>${item(e, -2)}</li>`).join("");
		});
	}
})();
