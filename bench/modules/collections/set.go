// map[int32]struct{}
package main

import "fmt"

func main() {
	s := map[int32]struct{}{}
	var x int64 = 1
	for i := 0; i < 2_000_000; i++ {
		x = x * 48271 % 2147483647
		s[int32(x%1_000_000)] = struct{}{}
	}
	hits := 0
	for i := 0; i < 2_000_000; i++ {
		x = x * 48271 % 2147483647
		if _, ok := s[int32(x%1_000_000)]; ok {
			hits++
		}
	}
	for i := 0; i < 500_000; i++ {
		x = x * 48271 % 2147483647
		delete(s, int32(x%1_000_000))
	}
	fmt.Println(len(s), hits)
}
