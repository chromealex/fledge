# Operators and interfaces: can agents write them?

An agent test of the syntax in [spec/interfaces.md](../../spec/interfaces.md) (EXPERIMENTAL, branch claude/interfaces).
Eight small tasks ([eval/tasks.py](eval/tasks.py)), each for a fresh general-purpose agent that had never seen
Fledge. It got SPEC.md, spec/interfaces.md, spec/generics.md and the task, and could not run anything: no
compiler, no shell, one attempt. `python3 eval/run.py prepare DIR` makes the folders, `python3 eval/run.py check DIR`
compiles and runs what the agents wrote (tokens: o200k, gpt-tokenizer via NODE_PATH).

| task | what it needs | compiles | right output | tokens |
|---|---|:-:|:-:|--:|
| t1-money | `+ - * == <` on a struct, `>` and `!=` derived, `+=` | yes | yes | 306 |
| t2-shapes | interface with a default, three impls, `[Shape]` | yes | yes | 340 |
| t3-best | `[T: Scored]` generic over two impls | yes | yes | 299 |
| t4-vec | `+ - *`, unary `-`, `==`, `+=` on a vector | yes | yes | 445 |
| t5-grid | `[]` and `[]=`, `g[i] += v` | yes | yes | 200 |
| t6-logger | default that calls a member, state in impls, `[Logger]` | yes | yes | 251 |
| t7-power | interface with an operator, `impl Num for long {}` | yes* | yes* | 182 |
| t8-events | interface values and a type switch with `match` | yes | yes | 248 |

8 of 8 compiled and printed the right output at the first attempt, with no feedback from the compiler. The
programs are in [eval/run1](eval/run1). Each agent used about 70k tokens (mostly reading the three spec files)
and 10-16 s.

*t7 first failed, by a compiler bug, not the agent's: the parser turned `[T: Num]` into `[T: num]` (its fix for
Rust/Swift constraint names) although the file declares `interface Num`. Fixed (a declared interface wins);
the same program then compiled and ran unchanged.

Two expected outputs in tasks.py were wrong at first (`str(3.0)` is `3.0`, not `3`); the agents' programs were
right. What the agents did not need: none used `impl ... for` with `Self` in the parameters (all wrote the type),
and all wrote operators as top-level functions, as the page shows. The test is small (8 programs, one run each),
so it shows that the syntax is learnable from the page, not an accuracy rate.
