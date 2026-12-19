// pmap: out[i] = floor(sqrt(i)) for i < n filled by THREADS goroutines (one chunk each), then summed in parallel.
package main

import (
	"fmt"
	"math"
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

// parallel runs body(lo, hi) on t chunks of 0..n in goroutines and waits for them
func parallel(n, t int, body func(k, lo, hi int)) {
	var wg sync.WaitGroup
	for k := range t {
		wg.Add(1)
		go func() {
			defer wg.Done()
			body(k, n*k/t, n*(k+1)/t)
		}()
	}
	wg.Wait()
}

func main() {
	n, _ := strconv.Atoi(os.Args[1])
	t := threads()
	runtime.GOMAXPROCS(t)
	out := make([]uint32, n)
	parallel(n, t, func(_, lo, hi int) {
		for i := lo; i < hi; i++ {
			out[i] = uint32(math.Sqrt(float64(i)))
		}
	})
	sums := make([]int64, t)
	parallel(n, t, func(k, lo, hi int) {
		s := int64(0)
		for _, v := range out[lo:hi] {
			s += int64(v)
		}
		sums[k] = s
	})
	total := int64(0)
	for _, s := range sums {
		total += s
	}
	fmt.Println(total)
}
