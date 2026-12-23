Write a program that merges intervals.

Each non-empty line of standard input is an interval `A B`: two integers with A <= B, between -10^15 and 10^15,
separated by spaces. The intervals come in any order. Two intervals are merged when they share at least one point
(`1 3` and `3 5` become `1 5`; `1 3` and `4 5` stay apart); merging goes on until no two intervals share a point.

Print the merged intervals in increasing order, one per line as `A B`, and then a line `total T`, where T is the sum
of `B - A` over the merged intervals. With no intervals, print only `total 0`.
