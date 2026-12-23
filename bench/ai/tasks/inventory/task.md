This program keeps an inventory. Each line of standard input is a command: `add ITEM N` adds N units of ITEM,
`remove ITEM N` takes N units away, or prints `error: not enough ITEM` and changes nothing when there are fewer.
At the end it prints every item that has units left, in alphabetical order, as `ITEM N`. Empty lines are ignored.

Add two commands:

- `report` prints `report: I items, U units`, where I is the number of items that have units left and U the sum of
  their units.
- `undo` takes back the last `add` or `remove` that changed the inventory and was not taken back yet; several
  `undo`s in a row go further back. When there is nothing to take back, it prints `error: nothing to undo`.
  A failed `remove` changed nothing, so `undo` skips it.

Everything else stays as it is.
