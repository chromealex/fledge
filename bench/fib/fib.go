package main

import (
	"fmt"
	"strconv"
)

func fib(n int32) int32 {
	if n < 2 {
		return n
	}
	return fib(n-1) + fib(n-2)
}

func main() {
	n, _ := strconv.Atoi("42")
	fmt.Println(fib(int32(n)))
}
