package main

import "fmt"

func main() {
	limit := int32(5_000_000)
	best, bestN := int32(0), int32(0)
	for i := int32(1); i < limit; i++ {
		n, steps := int64(i), int32(0)
		for n != 1 {
			if n&1 == 0 {
				n >>= 1
			} else {
				n = 3*n + 1
			}
			steps++
		}
		if steps > best {
			best, bestN = steps, i
		}
	}
	fmt.Println(bestN)
}
