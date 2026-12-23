// see churn.fdg
package main

import (
	"fmt"
	"os"
	"strconv"
	"sync"
)

type Node struct {
	id   int32
	name string
	next []int32
}

func work(t, n int32) int64 {
	live := make([]*Node, 1000)
	for i := range live {
		live[i] = &Node{id: int32(i)}
	}
	var total int64
	for i := int32(0); i < n; i++ {
		at := int64(i) * 7 % 1000
		x := live[at]
		total += int64(x.id) + int64(len(x.name)) + int64(len(x.next))
		live[at] = &Node{id: i%1000 + t, name: "node " + strconv.Itoa(int(i%1000)), next: []int32{i, t, 3, 4}}
	}
	return total
}

func main() {
	threads, _ := strconv.Atoi(os.Args[1])
	sums := make([]int64, threads)
	var wg sync.WaitGroup
	for t := range sums {
		wg.Add(1)
		go func() { defer wg.Done(); sums[t] = work(int32(t), 20_000_000) }()
	}
	wg.Wait()
	var all int64
	for _, s := range sums {
		all += s
	}
	fmt.Println(all)
}
