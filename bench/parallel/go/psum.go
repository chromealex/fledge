// psum: sum of the Collatz steps of 1..n; THREADS goroutines take blocks of 4096 from an atomic counter.
package main

import (
	"fmt"
	"os"
	"runtime"
	"strconv"
	"sync"
	"sync/atomic"
)

func threads() int {
	if t, err := strconv.Atoi(os.Getenv("THREADS")); err == nil && t > 0 {
		return t
	}
	return 28
}

func steps(x int64) int64 {
	s := int64(0)
	for x != 1 {
		if x%2 == 0 {
			x /= 2
		} else {
			x = 3*x + 1
		}
		s++
	}
	return s
}

func main() {
	n, _ := strconv.ParseInt(os.Args[1], 10, 64)
	t := threads()
	runtime.GOMAXPROCS(t)
	const block = 4096
	var next, total atomic.Int64
	var wg sync.WaitGroup
	for range t {
		wg.Add(1)
		go func() {
			defer wg.Done()
			local := int64(0)
			for {
				lo := next.Add(block) - block + 1
				if lo > n {
					break
				}
				for i := lo; i < lo+block && i <= n; i++ {
					local += steps(i)
				}
			}
			total.Add(local)
		}()
	}
	wg.Wait()
	fmt.Println(total.Load())
}
