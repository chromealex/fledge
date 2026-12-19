// Test data: pseudo random numbers, generation of the four tables as CSV text, and the CSV loader.
package main

import (
	"fmt"
	"strings"
)

// ---- random numbers and words ----
type Rng struct {
	state     int64
	syllables []string
}

// a generator with the fixed start state of the benchmark
func newRng() *Rng {
	return &Rng{state: 12345, syllables: strings.Split("ka lo mi ra to ne su vi de po ri an el or us ix", " ")}
}

// next raw value, 0 .. 2^31-1
func (r *Rng) next() int64 {
	r.state = (r.state*1103515245 + 12345) % 2147483648
	return r.state
}

// a value in 0 .. n-1
func (r *Rng) rand(n int) int {
	return int(r.next() / 256 % int64(n))
}

// k random syllables, the first letter in upper case
func (r *Rng) word(k int) string {
	var w strings.Builder
	for range k {
		w.WriteString(r.syllables[r.rand(16)])
	}
	s := w.String()
	return strings.ToUpper(s[:1]) + s[1:]
}

// one item of a list of choices
func (r *Rng) pick(choices []string) string {
	return choices[r.rand(len(choices))]
}

// ---- generation ----
const (
	nCities    = 40
	nCustomers = 30000
	nProducts  = 3000
	nOrders    = 300000
)

type Dataset struct {
	Cities, Customers, Products, Orders string
}

var (
	regions    = []string{"north", "south", "east", "west", "center"}
	tiers      = []string{"bronze", "silver", "gold", "platinum"}
	categories = []string{"books", "games", "garden", "tools", "music", "food", "toys", "sport", "home", "office",
		"pets", "beauty"}
	statuses = []string{"new", "paid", "shipped", "returned"}
)

func genCities(r *Rng) string {
	lines := []string{"id:int,name:text,region:text,pop:int\n"}
	for i := 1; i < nCities+1; i++ {
		k := 2 + r.rand(2)
		name := r.word(k)
		region := r.pick(regions)
		pop := 1000 + r.rand(900000)
		lines = append(lines, fmt.Sprintf("%d,%s,%s,%d\n", i, name, region, pop))
	}
	return strings.Join(lines, "")
}

func genCustomers(r *Rng) string {
	lines := []string{"id:int,name:text,city:int,age:int,tier:text\n"}
	for i := 1; i < nCustomers+1; i++ {
		first := r.word(2)
		last := r.word(3)
		city := 1 + r.rand(nCities)
		age := 18 + r.rand(60)
		t := r.pick(tiers)
		lines = append(lines, fmt.Sprintf("%d,%s %s,%d,%d,%s\n", i, first, last, city, age, t))
	}
	return strings.Join(lines, "")
}

func genProducts(r *Rng) string {
	lines := []string{"id:int,name:text,category:text,price:int,stock:int\n"}
	for i := 1; i < nProducts+1; i++ {
		name := r.word(3)
		cat := r.pick(categories)
		price := 100 + r.rand(50000)
		stock := r.rand(1000)
		lines = append(lines, fmt.Sprintf("%d,%s,%s,%d,%d\n", i, name, cat, price, stock))
	}
	return strings.Join(lines, "")
}

func genOrders(r *Rng) string {
	lines := []string{"id:int,cust:int,product:int,qty:int,day:int,status:text\n"}
	for i := 1; i < nOrders+1; i++ {
		cust := 1 + r.rand(nCustomers)
		product := 1 + r.rand(nProducts)
		qty := 1 + r.rand(10)
		day := r.rand(365)
		status := r.pick(statuses)
		lines = append(lines, fmt.Sprintf("%d,%d,%d,%d,%d,%s\n", i, cust, product, qty, day, status))
	}
	return strings.Join(lines, "")
}

// all four CSV texts, generated in the fixed order cities, customers, products, orders
func generate() Dataset {
	r := newRng()
	cities := genCities(r)
	customers := genCustomers(r)
	products := genProducts(r)
	orders := genOrders(r)
	return Dataset{cities, customers, products, orders}
}

// ---- CSV loading: the first line is the schema "name:type,...", type int or text ----

// parses a decimal integer with an optional leading minus sign
func parseLong(s string) int64 {
	neg := false
	i := 0
	if len(s) > 0 && s[0] == '-' {
		neg = true
		i = 1
	}
	var v int64
	for ; i < len(s); i++ {
		v = v*10 + int64(s[i]-'0')
	}
	if neg {
		return -v
	}
	return v
}

// Creates a table from CSV text. Empty lines are skipped.
func load(name, text string) *Table {
	t := newTable(name)
	lines := strings.Split(text, "\n")
	for _, part := range strings.Split(lines[0], ",") {
		nt := strings.Split(part, ":")
		addColumn(t, nt[0], nt[1] == "text")
	}
	n := len(t.Cols)
	ints := make([]int64, n)
	texts := make([]string, n)
	for _, line := range lines[1:] {
		if line == "" {
			continue
		}
		fields := strings.Split(line, ",")
		for i := range n {
			if t.Cols[i].IsText {
				texts[i] = fields[i]
			} else {
				ints[i] = parseLong(fields[i])
			}
		}
		addRow(t, ints, texts)
	}
	return t
}
