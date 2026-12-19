// pipe: producer -> THREADS worker goroutines (mix) -> collector, over buffered channels of 1024.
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

func mix(x uint32) uint32 {
	h := x
	for range 100 {
		h = h*1664525 + 1013904223
	}
	return h
}

func main() {
	n, _ := strconv.Atoi(os.Args[1])
	t := threads()
	runtime.GOMAXPROCS(t)
	in := make(chan uint32, 1024)
	out := make(chan uint32, 1024)
	go func() {
		for i := range n {
			in <- uint32(i)
		}
		close(in)
	}()
	var wg sync.WaitGroup
	for range t {
		wg.Add(1)
		go func() {
			defer wg.Done()
			for x := range in {
				out <- mix(x)
			}
		}()
	}
	go func() {
		wg.Wait()
		close(out)
	}()
	total := uint64(0)
	for v := range out {
		total += uint64(v)
	}
	fmt.Println(total)
}
