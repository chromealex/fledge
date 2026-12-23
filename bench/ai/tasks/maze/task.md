Write a program that finds the length of the shortest path through a maze.

Standard input starts with a line `W H` (width and height, 1 to 1000 each), followed by H lines of exactly W
characters: `#` is a wall, `.` is free, `S` is the start and `E` the end (each appears exactly once). A step goes
to one of the four neighbours (up, down, left, right) that is not a wall; the edge of the grid is a wall.

Print the smallest number of steps from `S` to `E`, or `-1` if `E` cannot be reached.
