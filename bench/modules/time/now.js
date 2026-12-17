// Reads the wall clock and the monotonic clock 10 million times each.
let recent = 0;
let ok = 0;
let last = 0;
for (let i = 0; i < 10000000; i++) {
    if (Date.now() > 1600000000000) {
        recent++;
    }
    const m = performance.now();
    if (m >= last) {
        ok++;
    }
    last = m;
}
console.log(recent + "\n" + ok);
