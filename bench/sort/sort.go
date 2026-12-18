package main

import (
	"cmp"
	"fmt"
	"slices"
)

type Person struct {
	id, score int32
	name      string
}

func check(people []Person) int64 {
	h := int64(0)
	for _, p := range people {
		h = (h*31 + int64(p.id)) % 1000000007
	}
	return h
}

func main() {
	var people []Person
	x := int64(42)
	for id := int32(0); id < 1_000_000; id++ {
		x = (x*1103515245 + 12345) % 2147483648
		people = append(people, Person{id, int32(x / 1024 % 100000), fmt.Sprintf("user%d", x%900000)})
	}
	slices.SortStableFunc(people, func(a, b Person) int { return cmp.Compare(b.score, a.score) })
	fmt.Println(check(people))
	slices.SortStableFunc(people, func(a, b Person) int { return cmp.Compare(a.name, b.name) })
	fmt.Println(check(people))
}
