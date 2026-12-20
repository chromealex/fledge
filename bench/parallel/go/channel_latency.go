// The same exchanges as bench/parallel/channel_latency.fdg. Time the entire
// batch, including the reply. The receiver checks the order of every value.
package main

import (
	"fmt"
	"slices"
	"sync"
	"time"
)

func answer(input <-chan int32, out chan<- int32, size int32) {
	var i int32
	for x := range input {
		if x != i {
			panic("out-of-order message")
		}
		i++
		if i%size == 0 {
			out <- i
		}
	}
}

func probe(capacity, size, gap, n int) {
	input := make(chan int32, capacity)
	reply := make(chan int32, capacity)
	var worker sync.WaitGroup
	worker.Add(1)
	go func() {
		defer worker.Done()
		answer(input, reply, int32(size))
	}()
	var samples []int64
	for i := 0; i <= n; i++ {
		if gap > 0 {
			time.Sleep(time.Duration(gap) * time.Millisecond)
		}
		start := time.Now()
		for j := 0; j < size; j++ {
			input <- int32(i*size + j)
		}
		got := <-reply
		elapsed := time.Since(start)
		if got != int32((i+1)*size) {
			panic("wrong reply")
		}
		if i > 0 {
			samples = append(samples, elapsed.Nanoseconds())
		}
	}
	close(input)
	worker.Wait()
	close(reply)
	if len(samples) != n {
		panic("wrong sample count")
	}
	slices.Sort(samples)
	fmt.Println(capacity, size, gap, n, samples[(50*n-1)/100], samples[(95*n-1)/100], samples[(99*n-1)/100])
}

func main() {
	fmt.Println("capacity messages gap_ms samples p50_ns p95_ns p99_ns")
	probe(1, 1, 0, 5000)
	probe(64, 1, 0, 5000)
	probe(1024, 1, 0, 5000)
	probe(1024, 1, 2, 100)
	probe(64, 32, 0, 500)
	probe(64, 128, 0, 500)
	probe(1024, 32, 0, 500)
	probe(1024, 128, 0, 500)
}
