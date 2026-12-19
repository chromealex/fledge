package main

import "fmt"

type Tree struct{ left, right *Tree }

func build(depth int32) *Tree {
	if depth == 0 {
		return &Tree{}
	}
	return &Tree{build(depth - 1), build(depth - 1)}
}

func size(t *Tree) int32 {
	if t.left == nil {
		return 1
	}
	return 1 + size(t.left) + size(t.right)
}

func main() {
	top := int32(16)
	long := build(top)
	for depth := int32(4); depth <= top; depth += 4 {
		rounds := int32(1) << (top - depth + 4)
		total := int32(0)
		for r := int32(0); r < rounds; r++ {
			total += size(build(depth))
		}
		fmt.Printf("%d trees of depth %d: %d\n", rounds, depth, total)
	}
	fmt.Println(size(long))
}
