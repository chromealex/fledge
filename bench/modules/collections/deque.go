// container/list (the standard library has no array deque)
package main

import (
	"container/list"
	"fmt"
)

func main() {
	d := list.New()
	var sum int64
	for i := int32(0); i < 10_000_000; i++ {
		d.PushBack(i)
		if i%3 == 0 {
			d.PushFront(i)
		}
		if i%2 == 0 {
			if e := d.Front(); e != nil {
				sum += int64(d.Remove(e).(int32))
			}
		}
		if i%5 == 0 {
			if e := d.Back(); e != nil {
				sum += int64(d.Remove(e).(int32))
			}
		}
	}
	fmt.Println(d.Len(), sum)
}
