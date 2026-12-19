package main

import "fmt"

func main() {
	n := int32(50_000_000)
	composite := make([]bool, n+1)
	count := int32(0)
	for i := int32(2); i <= n; i++ {
		if !composite[i] {
			count++
			for j := int64(i) * int64(i); j <= int64(n); j += int64(i) {
				composite[j] = true
			}
		}
	}
	fmt.Println(count)
}
