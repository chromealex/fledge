package main

import (
	"fmt"
	"os"
	"strconv"
)

func fib(n int) int {
	if n < 2 {
		return n
	}
	return fib(n-1) + fib(n-2)
}

func quick(a []float64, lo, hi int) {
	i, j := lo, hi
	pivot := a[(lo+hi)/2]
	for i <= j {
		for a[i] < pivot {
			i++
		}
		for a[j] > pivot {
			j--
		}
		if i <= j {
			a[i], a[j] = a[j], a[i]
			i++
			j--
		}
	}
	if lo < j {
		quick(a, lo, j)
	}
	if i < hi {
		quick(a, i, hi)
	}
}

func main() {
	n, _ := strconv.Atoi(os.Args[2])
	rounds, _ := strconv.Atoi(os.Args[3])
	switch os.Args[1] {
	case "iteration_pi_sum":
		last, total := 1.0, 0.0
		for r := 0; r < rounds; r++ {
			stop := n + int(last)
			last = 0
			for i := 1; i < stop; i++ {
				k := float64(i)
				last += 1 / (k * k)
			}
			total += last
		}
		fmt.Println(total)
	case "recursion_fibonacci":
		last, total := 0, 0
		for r := 0; r < rounds; r++ {
			last = fib(n + last%5)
			total += last
		}
		fmt.Println(total)
	default:
		a := make([]float64, n)
		seed, digest := int64(17), int64(0)
		for r := 0; r < rounds; r++ {
			for i := range a {
				seed = seed * 48271 % 2147483647
				a[i] = float64(seed) / 2147483648.0
			}
			quick(a, 0, n-1)
			for i, x := range a {
				digest += int64(x*2147483648.0) * int64(i+1)
			}
			digest %= 2147483647
		}
		fmt.Println(digest)
	}
}
