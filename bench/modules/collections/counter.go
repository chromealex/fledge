// map[int32]int32
package main

import (
	"fmt"
	"slices"
)

func main() {
	c := map[int32]int32{}
	var x int64 = 1
	for i := 0; i < 5_000_000; i++ {
		x = x * 48271 % 2147483647
		c[int32(x%100_000)]++
	}
	counts := make([]int32, 0, len(c))
	for _, n := range c {
		counts = append(counts, n)
	}
	slices.Sort(counts)
	slices.Reverse(counts)
	fmt.Println(len(c), counts[0], counts[1], counts[2], counts[3], counts[4])
}
