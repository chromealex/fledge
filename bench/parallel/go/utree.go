// utree: an irregular tree; a goroutine per child while depth k < n - 8, plain recursion below.
package main

import (
	"fmt"
	"os"
	"runtime"
	"strconv"
	"sync"
)

func threads() int {
	if t, err := strconv.Atoi(os.Getenv("THREADS")); err == nil && t > 0 {
		return t
	}
	return 28
}

func fmix32(x uint32) uint32 {
	x ^= x >> 16
	x *= 0x85EBCA6B
	x ^= x >> 13
	x *= 0xC2B2AE35
	x ^= x >> 16
	return x
}

type result struct{ nodes, sum uint64 }

func visit(id uint32, k, n int) result {
	h := fmix32(id)
	w := h
	for r := range uint32(100) {
		w = fmix32(w + r)
	}
	res := result{1, uint64(w)}
	if k >= n {
		return res
	}
	kids := int(h % 5)
	if k >= n-8 {
		for c := range kids {
			r := visit(h+uint32(c)+1, k+1, n)
			res.nodes += r.nodes
			res.sum += r.sum
		}
		return res
	}
	rs := make([]result, kids)
	var wg sync.WaitGroup
	for c := range kids {
		wg.Add(1)
		go func() { defer wg.Done(); rs[c] = visit(h+uint32(c)+1, k+1, n) }()
	}
	wg.Wait()
	for _, r := range rs {
		res.nodes += r.nodes
		res.sum += r.sum
	}
	return res
}

func main() {
	n, _ := strconv.Atoi(os.Args[1])
	runtime.GOMAXPROCS(threads())
	r := visit(1, 0, n)
	fmt.Printf("nodes %d sum %d\n", r.nodes, r.sum)
}
