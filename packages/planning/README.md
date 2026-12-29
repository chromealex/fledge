# planning

Decides what to do next, in [Fledge](https://github.com/chromealex/fledge): the cheapest row of actions to a goal (GOAP),
tasks that split into smaller ones (HTN), and behavior trees. The world is up to 64 facts, one bit of a `u64` each.

```fledge
use planning

const AXE: u64 = 1
const WOOD: u64 = 2

fn main() {
	let actions = [
		planning.Action { cost: 8, needs: planning.always(), set: WOOD, clear: 0 }, // gather branches
		planning.Action { cost: 2, needs: planning.always(), set: AXE, clear: 0 },
		planning.Action { cost: 3, needs: planning.Condition { yes: AXE, no: 0 }, set: WOOD, clear: 0 },
	]
	if let p = planning.plan(0, planning.Condition { yes: WOOD, no: 0 }, actions, 1000, 100000) {
		print($"cost {p.cost}: "+join(map(p.actions, a => str(a)), ", ")) // cost 5: 1, 2
	}
}
```

- `plan`: the cheapest actions from the facts of now to a goal
- `split_task`: tasks with methods; the first method that works is taken
- `tick`: goes through a behavior tree made with `sequence`, `selector`, `check` and `act`, and names the act to do now;
  `is_tree` checks the nodes
- `walk` and `is_sound`: the same for a `Tree`, which is one piece of memory instead of a struct for each node, for trees that
  are walked very often and for C, which can give its own memory; `tree` makes one
- `plan_told`, `split_task_told`, `tick_told` and `walk_told` do the same and call a function with a `Note` for all that happens: which
  world, action, method or node was looked at, and how it ended. That is for debuggers.

Nothing here changes the world: the caller does what the plan says. Every search has a limit for its work, and `Status`
tells whether there is no way or the limit was reached. Ties always resolve the same way.
