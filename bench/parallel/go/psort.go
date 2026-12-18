// psort: a[i] = fmix32(i) >> 1 sorted by a parallel merge sort: goroutines sort the halves (slices.Sort below
// n/THREADS) and merge them with a parallel merge.
package main

import (
	"fmt"
	"os"
	"runtime"
	"slices"
	"sort"
	"strconv"
	"sync"
)

func threads() int {
	if t, err := strconv.Atoi(os.Getenv("THREADS")); err == nil && t > 0 {
		return t
	}
	return 28
}

func fmix32(x uint32) uint32 {
	x ^= x >> 16
	x *= 0x85EBCA6B
	x ^= x >> 13
	x *= 0xC2B2AE35
	x ^= x >> 16
	return x
}

var grain int // below this many elements, sort and merge serially

// mergeSort sorts a, using tmp (same length) as scratch space
func mergeSort(a, tmp []int32) {
	if len(a) <= grain {
		slices.Sort(a)
		return
	}
	m := len(a) / 2
	var wg sync.WaitGroup
	wg.Add(1)
	go func() { defer wg.Done(); mergeSort(a[:m], tmp[:m]) }()
	mergeSort(a[m:], tmp[m:])
	wg.Wait()
	copy(tmp, a)
	merge(tmp[:m], tmp[m:], a)
}

// merge writes the sorted x and y into out; large merges are split at the middle of the longer input
func merge(x, y, out []int32) {
	if len(x) < len(y) {
		x, y = y, x
	}
	if len(out) <= grain {
		i, j := 0, 0
		for k := range out {
			if j >= len(y) || (i < len(x) && x[i] <= y[j]) {
				out[k] = x[i]
				i++
			} else {
				out[k] = y[j]
				j++
			}
		}
		return
	}
	mx := len(x) / 2
	my := sort.Search(len(y), func(j int) bool { return y[j] >= x[mx] })
	var wg sync.WaitGroup
	wg.Add(1)
	go func() { defer wg.Done(); merge(x[:mx], y[:my], out[:mx+my]) }()
	merge(x[mx:], y[my:], out[mx+my:])
	wg.Wait()
}

func main() {
	n, _ := strconv.Atoi(os.Args[1])
	t := threads()
	runtime.GOMAXPROCS(t)
	a := make([]int32, n)
	for i := range a {
		a[i] = int32(fmix32(uint32(i)) >> 1)
	}
	grain = max(n/t, 8192)
	mergeSort(a, make([]int32, n))
	sum := int64(0)
	for _, v := range a {
		sum += int64(v)
	}
	fmt.Println(sum, a[0], a[n/4], a[n/2], a[3*n/4], a[n-1])
}
