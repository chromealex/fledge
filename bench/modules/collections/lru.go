// The usual Go LRU: container/list in use order and a map to its elements
package main

import (
	"container/list"
	"fmt"
)

type item struct{ key, val int32 }

func main() {
	const capacity = 50_000
	order := list.New()
	idx := map[int32]*list.Element{}
	var x int64 = 1
	hits := 0
	for i := int32(0); i < 3_000_000; i++ {
		x = x * 48271 % 2147483647
		k := int32(x % 100_000)
		if e, ok := idx[k]; ok {
			order.MoveToFront(e)
			hits++
			continue
		}
		if len(idx) >= capacity {
			last := order.Back()
			delete(idx, last.Value.(item).key)
			order.Remove(last)
		}
		idx[k] = order.PushFront(item{k, i})
	}
	fmt.Println(len(idx), hits)
}
