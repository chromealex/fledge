// container/heap over a slice
package main

import (
	"container/heap"
	"fmt"
)

type ints []int32

func (h ints) Len() int           { return len(h) }
func (h ints) Less(i, j int) bool { return h[i] < h[j] }
func (h ints) Swap(i, j int)      { h[i], h[j] = h[j], h[i] }
func (h *ints) Push(x any)        { *h = append(*h, x.(int32)) }
func (h *ints) Pop() any {
	old := *h
	v := old[len(old)-1]
	*h = old[:len(old)-1]
	return v
}

func main() {
	h := &ints{}
	var x, sum int64 = 1, 0
	for i := 0; i < 2_000_000; i++ {
		x = x * 48271 % 2147483647
		heap.Push(h, int32(x%1_000_000_000))
		if i%2 == 1 {
			sum += int64(heap.Pop(h).(int32))
		}
	}
	prev, sorted := int32(-1), true
	for h.Len() > 0 {
		v := heap.Pop(h).(int32)
		if v < prev {
			sorted = false
		}
		prev = v
		sum += int64(v)
	}
	fmt.Println(sum, sorted)
}
