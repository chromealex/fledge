// ptree: 10 times build a binary tree of depth n and count its nodes, forking a goroutine for the left
// subtree in the top levels (k < n - 8) and recursing plainly below.
package main

import (
	"fmt"
	"os"
	"runtime"
	"strconv"
	"sync"
)

type Node struct{ left, right *Node }

func threads() int {
	if t, err := strconv.Atoi(os.Getenv("THREADS")); err == nil && t > 0 {
		return t
	}
	return 28
}

func build(d, cut int) *Node {
	if d == 0 {
		return &Node{}
	}
	if d <= cut {
		return &Node{build(d-1, cut), build(d-1, cut)}
	}
	var l *Node
	var wg sync.WaitGroup
	wg.Add(1)
	go func() { defer wg.Done(); l = build(d-1, cut) }()
	r := build(d-1, cut)
	wg.Wait()
	return &Node{l, r}
}

func count(n *Node, d, cut int) int64 {
	if n.left == nil {
		return 1
	}
	if d <= cut {
		return 1 + count(n.left, d-1, cut) + count(n.right, d-1, cut)
	}
	var l int64
	var wg sync.WaitGroup
	wg.Add(1)
	go func() { defer wg.Done(); l = count(n.left, d-1, cut) }()
	r := count(n.right, d-1, cut)
	wg.Wait()
	return 1 + l + r
}

func main() {
	n, _ := strconv.Atoi(os.Args[1])
	runtime.GOMAXPROCS(threads())
	cut := 8 // remaining depth at or below which we stop forking: fork while depth k < n - 8
	total := int64(0)
	for range 10 {
		total += count(build(n, cut), n, cut)
	}
	fmt.Println(total)
}
