Write a program that puts tasks in an order that respects their dependencies.

Each non-empty line of standard input is `NAME: DEP DEP ...`: the task NAME depends on each DEP, which must come
before it. The list after the colon may be empty, and spaces around the colon and between names may vary. Names are
made of lower-case letters, digits and `_`. A name may appear on several lines (its dependencies are all of them
together), may name the same dependency twice, and may appear only as a dependency.

Print every task once, one per line, so that each comes after all of its dependencies. When several tasks could come
next, take the one that is first in alphabetical (byte) order. If no such order exists because the dependencies
form a cycle, print only the line `cycle`.
