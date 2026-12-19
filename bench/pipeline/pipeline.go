package main

import "fmt"

func main() {
	xs := make([]int32, 5_000_000)
	for i := range xs {
		xs[i] = int32(int64(i) * 7919 % 1000003)
	}
	total := int64(0)
	for r := int32(1); r < 21; r++ {
		low := r * 40000
		for _, x := range xs {
			if x > low {
				total += int64(x * r % 1000)
			}
		}
	}
	fmt.Println(total)
}
