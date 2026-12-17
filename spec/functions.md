# Functions as values

`fn(int, int) -> int` is the type of a function that takes two ints and gives an int; `fn(str)` gives nothing.
Parameters and results use the types of variables: `int`, not `u8`.

```
fn apply(f: fn(int) -> int, x: int) -> int {
    return f(x)
}
fn double(x: int) -> int {
    return x * 2
}
fn adder(n: int) -> fn(int) -> int {
    return x => x + n                   // n is copied into the function value
}

fn main() {
    print(apply(double, 5))              // 10: a named function
    print(apply(x => x + 1, 5))          // 6: an inline function
    let add3 = adder(3)
    print(add3(4))                       // 7
    let k = 10
    let scale: fn(int) -> int = x => x * k
    let ops: {str: fn(int) -> int} = {"double": double, "scale": scale}
    let f = ops["scale"]
    print(f(2))                          // 20
    print(sum(map([1, 2], scale)))       // 30: function values work in the built-ins
}
```

- A function value is made from the name of a function of yours (also `file.name`), or from an inline function
  `x => value`, `(a, b) => value` or `() => value` where a fn type is wanted: a typed `let`, an argument, a
  field, an item, a `return`. Without a known type, `let f = x => x + 1` is an error; write
  `let f: fn(int) -> int = x => x + 1`.
- `let f = double` takes the type of `double`. Built-ins and variants are not values; wrap them: `x => abs(x)`.
- A variable, parameter or field of a fn type is called like a function: `f(x)`, `op.f(a, b)`. Call another
  expression after storing it: `let f = ops["scale"]`, then `f(2)`.
- An inline function may read all visible names. It gets a copy of each one when it is made, as an argument
  would; it cannot change them (FDG0007). Arrays, maps and structs are shared, as with arguments, so
  `x => push(seen, x)` adds to `seen`.
- An inline function of type `fn(...)` without a result must be a call, such as `x => print(x)`.
- Function values can be stored in variables, fields, arrays and map values. They have no `==`, are not map
  keys, and `print` and `str` do not take them.
- Calling a function value costs one indirect call. In map, filter, sum and the others an inline function
  written in the call is still a plain loop, which release builds may run on all cores; a variable of a fn
  type there is called for each item, on one core.
- Making an inline function that uses names around it allocates a few bytes; one that uses none does not.
