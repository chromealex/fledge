package main

import "fmt"

func dot(a, b []int32) int32 {
	var s int32
	for i, x := range a {
		s += x * b[i]
	}
	return s
}

func main() {
	n := int32(4096)
	a, b := make([]int32, n), make([]int32, n)
	for i := range n {
		a[i], b[i] = i%13, i%7
	}
	total := int64(0)
	for r := range int32(1000000) {
		a[r&(n-1)] = r & 15
		total += int64(dot(a, b))
	}
	fmt.Println(total)
}
