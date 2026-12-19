// The JavaScript that tests/js/interop.fdg imports.
export const t_add = (a, b) => a + b;
export const t_upper = s => s.toUpperCase();
export const t_sum = a => a.reduce((x, y) => x + y, 0);
export function t_fill(a) {
	for (let i = 0; i < a.length; i++) a[i] = i * 10;
}
export const t_big = x => x * 2;
export const t_not = b => !b;
export const t_make = () => ({ name: "a JavaScript object" });
export const t_field = o => o.name;
export const t_twice = (f, x) => f(f(x));
export const t_greet = f => f("hi");
let kept;
export const t_store = f => {
	kept = f;
};
export const t_objects = a => a.filter(x => x !== undefined).length;
export const stored = n => kept(n);
