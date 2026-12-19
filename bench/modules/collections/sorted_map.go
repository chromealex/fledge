// github.com/google/btree (the standard library has no sorted map)
package main

import (
	"fmt"

	"github.com/google/btree"
)

type entry struct{ key, val int32 }

func main() {
	m := btree.NewG(32, func(a, b entry) bool { return a.key < b.key })
	var x int64 = 1
	for i := int32(0); i < 500_000; i++ {
		x = x * 48271 % 2147483647
		m.ReplaceOrInsert(entry{int32(x % 2_000_000), i})
	}
	var found, sum int64
	for i := 0; i < 500_000; i++ {
		x = x * 48271 % 2147483647
		if e, ok := m.Get(entry{key: int32(x % 2_000_000)}); ok {
			found++
			sum += int64(e.val)
		}
	}
	for i := 0; i < 100_000; i++ {
		x = x * 48271 % 2147483647
		m.Delete(entry{key: int32(x % 2_000_000)})
	}
	var inside int64
	for i := 0; i < 10_000; i++ {
		x = x * 48271 % 2147483647
		lo := int32(x % 2_000_000)
		m.AscendRange(entry{key: lo}, entry{key: lo + 1000}, func(entry) bool {
			inside++
			return true
		})
	}
	var check, n int64
	m.Ascend(func(e entry) bool {
		n++
		check += int64(e.key) * (n % 7)
		return true
	})
	fmt.Println(m.Len(), found, sum, inside, check)
}
