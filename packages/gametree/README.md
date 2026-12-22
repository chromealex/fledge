# gametree

Finds a good move in any game of two sides that take turns and see everything, in
[Fledge](https://github.com/chromealex/fledge): board games, tactics, puzzles with an opponent. You give the rules as five
functions.

```fledge
use gametree

struct Heap { // take 1 to 3 from a heap; who takes the last one wins
	left, side: int
}

fn moves(s: Heap) -> [int] {
	return range(1, min(s.left, 3)+1)
}

fn play(s: Heap, take: int) -> Heap {
	return Heap { left: s.left-take, side: 1-s.side }
}

fn side(s: Heap) -> int {
	return s.side
}

fn over(s: Heap) -> long? { // the final score for side 0
	if s.left>0 { return none }
	return s.side==0 ? -gametree.WIN : gametree.WIN
}

fn value(s: Heap) -> long { // how good a state looks for side 0
	return 0
}

fn main() {
	let rules = gametree.Rules { moves: moves, play: play, side: side, over: over, value: value }
	if let found = gametree.best_move(rules, Heap { left: 10, side: 0 }, 12, 100000) { print(found.move) } // 2
}
```

- `best_move`: looks at all moves of both sides up to a depth (alpha-beta, one move deeper each time) within a number of
  states
- `sampled_move`: plays many random games (Monte Carlo tree search) with a generator of `random.pcg`; good where `value`
  knows little

Both also tell the score of every first move and how the game may go on. The same rules, state and limits give the same
move on every machine.
