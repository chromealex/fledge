# C++23 reference for small programs

Built with `clang++ -std=c++23 -O2 main.cpp` (Apple clang 17, libc++). One file, only the standard library.
Signed overflow, reading out of range and using a moved-from or dangling value are undefined behaviour: the
program may print anything. No exceptions are caught for you: an uncaught one ends the program with an error.

## A program

```cpp
#include <iostream>
#include <iterator>
#include <sstream>
#include <string>
#include <vector>

int main(int argc, char** argv) {
    std::vector<std::string> args(argv + 1, argv + argc);   // without the program name
    std::ios::sync_with_stdio(false);
    std::cin.tie(nullptr);
    std::string text((std::istreambuf_iterator<char>(std::cin)), std::istreambuf_iterator<char>());
    std::istringstream in(text);
    std::string line;
    std::string out;
    while (std::getline(in, line)) {           // without "\n"; a last line without "\n" is still read
        if (!line.empty() && line.back() == '\r') line.pop_back();
        if (line.find_first_not_of(" \t") == std::string::npos) continue;
        out += line + '\n';
    }
    std::cout << out;
}
```

- `std::cin >> n >> word` reads whitespace-separated values; check the stream: `while (std::cin >> x)`.
- `std::endl` flushes every time: write `'\n'`.
- `return 1;` from main or `std::exit(1)` for an exit code; `std::cerr << "bad\n"` for errors.
- `std::print("{} {}\n", a, b)` and `std::println` exist in C++23 (`<print>`).

## Numbers

| Type | Notes |
|---|---|
| `int` | 32 bits: overflows at about 2.1 billion, and signed overflow is undefined |
| `long long`, `int64_t` | 64 bits (`<cstdint>`); `long` is also 64 bits on this machine |
| `unsigned`, `uint64_t`, `size_t` | wrap; mixing signed and unsigned in comparisons converts to unsigned |
| `double` | 64-bit float |
| `__int128` | clang extension; no stream output |

| Call | Result |
|---|---|
| `std::stoll("42")`, `std::stoi(s)`, `std::stod(s)` | skip leading whitespace, stop at junk; throw `std::invalid_argument` if no number, `std::out_of_range` if too large |
| `std::from_chars(p, p + n, value)` | `<charconv>`: no whitespace, no `+`, no exceptions; check `ec == std::errc()` and `ptr` |
| `std::to_string(n)` | for integers; for doubles it prints 6 decimals |
| `a / b`, `a % b` | integer division rounds towards zero; `%` has the sign of the left side; division by zero is undefined |
| `std::abs`, `std::min`, `std::max`, `std::gcd`, `std::lcm` | `<cstdlib>`, `<algorithm>`, `<numeric>`; both arguments of min/max must have the same type |
| `std::sqrt`, `std::floor`, `std::round`, `std::llround`, `std::pow` | `<cmath>`; `round` rounds halves away from zero |
| `std::numeric_limits<long long>::max()` | `<limits>` |
| `std::format("{:.2f}", x)`, `"{:05}"`, `"{:<8}"`, `"{:>8}"` | `<format>` |
| `__builtin_add_overflow(a, b, &r)`, `__builtin_mul_overflow` | detect overflow |

Literals: `5` is int, `5LL` long long, `5ULL`, `1'000'000`. `1 << 40` overflows int: write `1LL << 40`.

## Strings

`std::string` holds bytes. `s.size()` counts bytes; `s[i]` is a `char` (signed on this machine: cast to
`unsigned char` before `<cctype>` functions). `std::string_view` is a non-owning view: never keep one to a temporary.

| Call | Result |
|---|---|
| `s.substr(pos, n)` | copy; throws `out_of_range` if `pos > size()` |
| `s.find("ab")`, `s.find('x', from)`, `s.rfind(...)`, `s.find_first_of(" \t")`, `s.find_first_not_of(...)` | `std::string::npos` if absent |
| `s.starts_with("ab")`, `s.ends_with('x')`, `s.contains("ab")` | C++20 / C++23 |
| `s.push_back(c)`, `s += t`, `s.append(n, c)`, `s.insert(i, t)`, `s.erase(i, n)`, `s.pop_back()` | |
| `s.replace(pos, n, t)` | one place; replace all with a find loop |
| `std::tolower(c)`, `std::isdigit(c)`, `std::isalpha(c)`, `std::isspace(c)` | `<cctype>`, for `unsigned char` values |
| `std::string(n, c)`, `std::string(it1, it2)` | construct |
| `std::getline(stream, s, ',')` | split by a delimiter |
| `std::istringstream in(s); while (in >> w)` | split on whitespace |
| `a < b`, `a == b`, `a.compare(b)` | compare bytes (as `char`, signed!: bytes above 127 sort first) |
| `std::ranges::reverse(s)`, `std::ranges::transform(s, s.begin(), ::tolower)` | `<algorithm>` |
| `std::views::split(s, ',')` | `<ranges>`, gives subranges; turn each into `std::string(r.begin(), r.end())` |
| `std::regex` | `<regex>`: slow but available; `std::regex_search`, `std::sregex_iterator` |

There is no `split`, `join`, `trim` or `to_lower` for strings in the standard library: write small helpers.

## Containers

| Type | Use |
|---|---|
| `std::vector<T>` | `push_back`, `emplace_back`, `pop_back`, `back()`, `size()`, `insert(v.begin() + i, x)`, `erase(v.begin() + i)`, `resize(n)` |
| `std::deque<T>` | `push_front`, `pop_front`: queues |
| `std::queue<T>`, `std::stack<T>` | adapters: `push`, `pop` (returns nothing), `front`/`top` |
| `std::priority_queue<T>` | max-heap; min-heap: `std::priority_queue<T, std::vector<T>, std::greater<T>>` |
| `std::map<K, V>` | sorted by key; `m[k]` inserts a default value if missing; `m.find(k) != m.end()`, `m.contains(k)` |
| `std::unordered_map<K, V>` | hash map, unordered iteration |
| `std::set<T>`, `std::unordered_set<T>` | `insert(x).second` is false if present; `count`, `contains`, `erase` |
| `std::pair<A, B>`, `std::tuple<...>` | compare item by item; `auto [a, b] = p;` |
| `std::optional<T>` | `<optional>`; `if (o) *o`, `o.value_or(0)` |
| `std::array<T, N>` | fixed size |

- `m[k]++` counts (new keys start at 0). Reading `m[k]` adds the key: use `find` or `contains` to only look.
- `for (auto& [k, v] : m)` iterates a map; `const auto&` to read only.
- Iterators and references into a vector are invalidated by `push_back` that grows it.
- `std::vector<std::vector<int>> g(h, std::vector<int>(w, 0));`
- Erasing in a loop: `it = m.erase(it)`; or `std::erase_if(v, pred)` (C++20).

## Algorithms

```cpp
std::sort(v.begin(), v.end());                                      // not stable
std::stable_sort(v.begin(), v.end(), [](const auto& a, const auto& b) {
    if (a.n != b.n) return a.n > b.n;                                // count descending
    return a.name < b.name;                                          // then name ascending
});
std::ranges::sort(v, {}, &Entry::name);                              // by a member
auto it = std::find(v.begin(), v.end(), x);
long long total = std::accumulate(v.begin(), v.end(), 0LL);          // <numeric>; 0 instead of 0LL sums in int
auto mx = *std::max_element(v.begin(), v.end());                     // undefined for an empty v
bool any = std::ranges::any_of(v, [](int x) { return x < 0; });
v.erase(std::unique(v.begin(), v.end()), v.end());                   // adjacent duplicates, after sorting
```

- A comparator must be a strict weak order: return `a < b`, never `a <= b` (that is undefined behaviour in sort).
- `std::lower_bound`, `std::upper_bound`, `std::binary_search` on sorted ranges.
- `std::reverse`, `std::count`, `std::count_if`, `std::min_element`, `std::iota`, `std::partial_sum`, `std::next_permutation`.

## Structs, classes, errors

```cpp
struct Point {
    double x = 0, y = 0;
    auto operator<=>(const Point&) const = default;   // ==, <, ... by fields in order
};

struct Shape {
    std::string name;
    std::vector<Point> points;
    double area() const {
        double s = 0;
        for (size_t i = 0; i < points.size(); i++) {
            const Point& a = points[i];
            const Point& b = points[(i + 1) % points.size()];
            s += a.x * b.y - b.x * a.y;
        }
        return std::abs(s) / 2;
    }
};

std::optional<Point> parse_point(const std::string& s) {
    std::istringstream in(s);
    Point p;
    if (!(in >> p.x >> p.y)) return std::nullopt;
    return p;
}
```

- Errors: return `std::optional`, `std::expected<T, E>` (C++23, `<expected>`), or throw `std::runtime_error("msg")`
  and catch it with `try { } catch (const std::exception& e) { e.what(); }`.
- Pass large values as `const T&`; return by value (moves are cheap).
- `std::unique_ptr<T>` / `std::make_unique<T>(...)` for owned heap objects, e.g. tree nodes; `std::variant` for sum types.
- Recursive types: a struct can hold `std::vector<Self>` or `std::unique_ptr<Self>`, not `Self` itself.
- Lambdas: `[&]` captures by reference, `[=]` by copy; recursive lambdas: `auto f = [&](auto&& self, int n) -> int { ... }; f(f, 5);`
  or `std::function<int(int)> f = ...` (`<functional>`).

## Mistakes that cost time

- Missing `#include`: libc++ includes less transitively than other libraries. Include every header you use:
  `<algorithm>`, `<numeric>`, `<cstdint>`, `<cmath>`, `<map>`, `<unordered_map>`, `<sstream>`, `<iomanip>`, `<optional>`...
- `int` sums overflow: use `long long`; `std::accumulate(..., 0)` sums in int.
- `size_t` minus one at 0 wraps to a huge number: `for (size_t i = v.size() - 1; i >= 0; i--)` never ends.
- `v.size() - 1` when v is empty; comparing `int` with `size()` warns and converts.
- `m[k]` in a condition inserts the key.
- `std::cin >> s` stops at whitespace; mixing it with `getline` leaves the line break behind.
- `char` is signed: `std::isalpha(c)` with a byte above 127 is undefined; cast to `unsigned char`.
- `std::stoi` throws on bad input: wrap it, or check the characters first.
- `std::to_string(2.5)` is `"2.500000"`; use `std::format` or `std::ostringstream` with `std::setprecision`.
- `std::setprecision(2)` without `std::fixed` sets significant digits, not decimals.
- Output of `double`: `std::cout << 0.1 + 0.2` prints `0.3` (6 significant digits by default).
- Undefined behaviour does not crash reliably: an out-of-range `v[i]` may print garbage. `v.at(i)` checks.
- Deep recursion overflows the 8 MB stack on big input.

## Headers often used here

| Header | For |
|---|---|
| `<iostream>`, `<sstream>`, `<fstream>`, `<iomanip>`, `<print>` | input, output, formatting |
| `<string>`, `<string_view>`, `<charconv>`, `<cctype>`, `<format>` | text |
| `<vector>`, `<deque>`, `<queue>`, `<stack>`, `<map>`, `<set>`, `<unordered_map>`, `<unordered_set>`, `<array>` | containers |
| `<algorithm>`, `<numeric>`, `<ranges>`, `<iterator>`, `<functional>` | algorithms |
| `<optional>`, `<variant>`, `<expected>`, `<tuple>`, `<utility>`, `<memory>` | values |
| `<cstdint>`, `<limits>`, `<cmath>`, `<cstdlib>` | numbers |
| `<regex>` | regular expressions |
| `<chrono>` | `std::chrono::year_month_day`, `sys_days` for dates |

## Output

- `std::cout << a << ' ' << b << '\n';`
- `std::cout << std::fixed << std::setprecision(2) << x;` for 2 decimals (`<iomanip>`); it stays set for later outputs.
- `std::cout << std::format("{} {:.2f}\n", name, x);`
- `bool` prints as `1`/`0` unless `std::boolalpha`.
- `char` prints as a character, `int8_t` too: cast to `int` to print a number.
- Build one `std::string` and print it once for many lines, or use `'\n'` with sync_with_stdio(false).

## More about the language

- `auto x = 5;` deduces int; `auto x = 5LL;` long long; `const auto& r = v[0];` binds a reference.
- Range for: `for (auto& x : v)`; `for (int i = 0; i < (int)v.size(); i++)`.
- Structured bindings: `auto [q, r] = std::pair{a / b, a % b};`
- `if (auto it = m.find(k); it != m.end()) { it->second; }`
- `enum class Kind { Add, Remove };` with `switch` and `case Kind::Add:` (add `break`).
- `constexpr int N = 100;`
- `using Grid = std::vector<std::string>;`
- Functions must be declared before use: put helpers above `main` or declare them first.
- `std::move(x)` to transfer ownership; x is then valid but unspecified.
- `nullptr`, not `NULL`.
- `static_cast<long long>(x)` for conversions; C-style `(long long)x` also works.

## Checks before answering

- Is every header included that a name needs?
- Can any `int` overflow for the allowed input? Use `long long`.
- Is every index inside the container on every path, also for empty input?
- Do the examples come out exactly, including spaces, blank lines and the final line break?
- Are ties sorted as the task says? Is the comparator strict?

## Compiler messages and what they mean

| Message | Fix |
|---|---|
| `use of undeclared identifier 'x'` | a typo, a missing `std::`, a missing header, or a function used before its declaration |
| `no member named 'contains' in 'std::vector<int>'` | that container lacks the function: use `std::ranges::find` |
| `no matching function for call to 'max'` | the two arguments have different types: `std::max<long long>(a, b)` |
| `implicit instantiation of undefined template 'std::basic_istringstream<char>'` | `#include <sstream>` |
| `no viable overloaded '='` / `no viable conversion` | the types do not match: check `const`, references, `std::string` vs `char` |
| `invalid operands to binary expression` | an operator not defined for the type, e.g. `==` on a struct without `operator==` |
| `cannot bind non-const lvalue reference to an rvalue` | a temporary passed to `T&`: take `const T&` or a value |
| `call to deleted constructor of 'std::unique_ptr'` | unique_ptr cannot be copied: `std::move` it |
| `expected ';' after expression`, `expected '}'` | a missing semicolon after a struct or a statement |
| `comparison of integers of different signs` (warning) | cast: `i < (int)v.size()` or use `size_t` |
| `variable length arrays are a C99 feature` (warning) | use `std::vector` |
| `libc++abi: terminating due to uncaught exception of type std::invalid_argument: stoll: no conversion` | at run time: a bad number reached `std::stoll` |
| `Segmentation fault`, `Abort trap` | at run time: an index out of range, a null pointer, a dangling reference, or recursion too deep |

## Generic code in short

```cpp
template <typename T>
T largest(const std::vector<T>& xs) {
    T best = xs.at(0);
    for (const T& x : xs) best = std::max(best, x);
    return best;
}

auto by_len = [](const std::string& a, const std::string& b) { return a.size() < b.size(); };
std::sort(words.begin(), words.end(), by_len);
```

- `auto` parameters in lambdas make them generic: `[](const auto& a, const auto& b) { return a < b; }`.
- Concepts: `template <std::integral T>` (`<concepts>`).
- `std::hash<T>` exists for numbers and strings; for a `std::pair` key use `std::map` or write a hash.

## Memory and copying

- Containers copy on assignment: `auto b = a;` copies a vector; `auto& b = a;` names the same one.
- Passing by value copies: take `const std::vector<T>&` for input.
- References and iterators into a vector die when it grows; indices stay valid.
- No garbage collector: values die at the end of their scope; containers free their items.
- `new`/`delete` are not needed for small programs: use containers and `std::unique_ptr`.

## Bit operations and integers

- `&`, `|`, `^`, `~`, `<<`, `>>`; shifting a signed negative number or by too many bits is undefined.
- `<bit>`: `std::popcount`, `std::countr_zero`, `std::bit_width` (on unsigned types).
- `INT64_MAX`, `INT64_MIN` from `<cstdint>`.
- Unsigned arithmetic wraps; signed overflow is undefined: check before, e.g. `if (a > LLONG_MAX - b)`.

## Recursion

- The default stack is 8 MB: about 100,000 frames of a small function. Deeper needs a loop with a `std::vector` as stack.
