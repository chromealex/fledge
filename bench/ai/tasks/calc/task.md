Write a calculator for integer expressions.

Each line of standard input is one expression. Print one line for each: its value, or `error` if the line is not a
valid expression or divides by zero. Lines that are empty or only spaces print nothing.

An expression has whole numbers written with digits only (at most 12 of them), the operators `+`, `-`, `*`, `/`,
a unary minus (`-5`, `--5`, `-(2+3)`) and parentheses. Spaces and tabs may stand between any two parts.
`*` and `/` bind tighter than `+` and `-`; operators of the same kind go from left to right; unary minus binds
tightest. `/` divides and rounds towards zero (`-7/2` is `-3`). Use 64-bit signed integers: no value in the tests
goes beyond them. Anything else on a line (other characters, a missing number, an unclosed parenthesis) is an error.
