# Operators and interfaces

Experimental in 1.0: may change in a 1.x release (`fledge spec stability`).

Fledge has no methods: every function is called as `f(x, ...)`. An operator is a function named by the operator; an interface is a list of
functions that a type provides.

## Operators of your types

```
struct Fixed {
	raw: long
}

fn +(a: Fixed, b: Fixed) -> Fixed {
	return Fixed { raw: a.raw + b.raw }
}

fn *(a: Fixed, i: long) -> Fixed {    // the types pick the function
	return Fixed { raw: a.raw * i }
}

fn -(a: Fixed) -> Fixed {             // one parameter: unary minus
	return Fixed { raw: -a.raw }
}

fn ==(a: Fixed, b: Fixed) -> bool {   // gives != too
	return a.raw == b.raw
}

fn <(a: Fixed, b: Fixed) -> bool {    // gives > <= >= too
	return a.raw < b.raw
}

struct Grid {
	cells: [f64]
}

fn [](g: Grid, i: int) -> f64 {       // g[i]
	return g.cells[i]
}

fn []=(g: Grid, i: int, x: f64) {     // g[i] = x
	g.cells[i] = x
}
```

- Operators you can define: `+ - * / % & | ^ << >>` with two parameters, `-` and `~` with one, `==` and `<`
  (two of one type, result bool), `[]` and `[]=`. One side must be a struct or enum of yours.
- `!=` is `!(a == b)`; `a > b` is `b < a`, `a <= b` is `!(b < a)`, `a >= b` is `!(a < b)`. `x += v` is
  `x = x + v`, and `g[i] += v` is `g[i] = g[i] + v`; each needs the operators it uses.
- A number literal takes the type of the parameter: with `*(Fixed, long)`, `x * 2` passes a long.
- `&&`, `||`, `!`, `??` and `=` cannot be defined. `==` of your type is not used by `contains`, `sort` or `match`.

## Interfaces

```
interface Shape {
	fn area(s: Self) -> f64
	fn name(s: Self) -> str {          // a default: types may leave it out
		return "shape"
	}
}

struct Circle {
	r: f64
}

struct Rect {
	w: f64
	h: f64
}

impl Shape for Circle {
	fn area(c: Circle) -> f64 {        // or c: Self
		return 3.14 * c.r * c.r
	}
}

impl Shape for Rect {
	fn area(r: Rect) -> f64 {
		return r.w * r.h
	}
	fn name(r: Rect) -> str {
		return "rect"
	}
}

fn total[T: Shape](items: [T]) -> f64 {    // static: an instance per type
	return sum(items, x => area(x))
}

fn main() {
	let all: [Shape] = [Circle { r: 1.0 }, Rect { w: 2.0, h: 3.0 }]  // dynamic
	print(total(all))
	print(name(all[0]))
	match all[1] {
		Rect(r) => print(r.w)              // which type it holds
		_ => {}
	}
}
```

- The first parameter of each function is the value itself, of type `Self`. Call it `area(x)`, for any type
  that implements the interface. Another file calls `shapes.area(x)`, and implements the interface for its types
  with `impl shapes.Shape for Square`.
- `impl Shape for T` gives every function without a default; an impl holds nothing else. T is a struct, an
  enum, a number, bool or str. Two interfaces may have a function of the same name.
- An interface is a constraint of a type parameter, alone or with others: `[T: Shape + ord]`.
- A value of an interface holds a value of any type that implements it: a T becomes a `Shape` where one is
  expected. A `match` on it has an arm per type, named like the type, and always needs `_ => ...`: more types
  may implement the interface later (plugins, below). If types of several files share a name, those outside the
  interface's file have their file in front: `round_Circle(c) => ...` for the Circle of round.fdg.
- An interface may list operators, as `fn +(a: Self, b: Self) -> Self`. A type gives them by the operator
  functions of the program, or, for numbers, by the operators of the language:

```
interface Real {
	fn +(a: Self, b: Self) -> Self
	fn -(a: Self, b: Self) -> Self
	fn *(a: Self, b: Self) -> Self
}

struct Fixed {
	raw: long
}

fn +(a: Fixed, b: Fixed) -> Fixed {
	return Fixed { raw: a.raw + b.raw }
}

fn -(a: Fixed, b: Fixed) -> Fixed {
	return Fixed { raw: a.raw - b.raw }
}

fn *(a: Fixed, b: Fixed) -> Fixed {
	return Fixed { raw: a.raw * b.raw >> 16 }
}

impl Real for f64 {}
impl Real for Fixed {}

fn lerp[T: Real](a: T, b: T, t: T) -> T {
	return a + (b - a) * t
}
```

- A function whose parameters after the first use `Self`, or an operator, cannot be called on a value of the
  interface (it would not know that both are the same type); it works through generics.
- Interfaces take no type parameters; generic structs cannot implement one yet; operators cannot be generic.

## How it works

What is promised: calls on a value of an interface reach the function of the type it holds, generic functions
get an instance per type, and a default is used where an impl leaves a function out. Not promised: how a value
of an interface is kept in memory. It is opaque, also to C (it cannot cross `extern fn` or an export).

In 1.0 the program is compiled as a whole, so all types of an interface are known: a value of `Shape` holds a
tag of its type, and `area` of a `Shape` switches on it and calls `area` of that type, which compilers make a
jump table or a few compares, and can inline. Operators are calls of their functions, inlined like any small
function.

## Vtables and plugins

Planned for 1.0, unavailable in this preview: types from a plugin (a library loaded at run time) implementing an interface of the program.
Values of an interface then carry a table of functions (a vtable) where the type is not known when the program
is compiled. Source stays the same: that is why a `match` on an interface value needs `_`, and why the layout is
not promised. There is no inheritance, of structs or of interfaces, and none is planned: an interface lists
functions, and a type implements each interface on its own.

## Errors

FDG0016: a type that does not implement an interface it is used as, an impl that lacks a function or has one
of another signature, a constraint missing in a generic function. FDG0006: an operator with wrong parameters,
or no operator for the types of both sides. FDG0004: an operator or impl defined twice. FDG0008: a `match` on an interface value without `_`.
