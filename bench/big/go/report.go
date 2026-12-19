// Text output: result tables and the final region report.
package main

import (
	"fmt"
	"strconv"
	"strings"
)

const maxShown = 20

func rtrim(s string) string { return strings.TrimRight(s, " ") }

func padRight(s string, w int) string { return s + strings.Repeat(" ", w-len(s)) }

func padLeft(s string, w int) string { return strings.Repeat(" ", w-len(s)) + s }

// text of a cell of the result: column c of stored row r
func cell(res *Result, c, r int) string {
	if res.IsText[c] {
		return res.Texts[c][r]
	}
	return strconv.FormatInt(res.Ints[c][r], 10)
}

// The lines printed for the result of a statement.
func formatResult(res *Result) []string {
	if res.Err != "" {
		return []string{"error: " + res.Err}
	}
	if !res.IsTable {
		return res.Lines
	}
	n := len(res.Order)
	shown := min(n, maxShown)
	nc := len(res.Names)
	widths := make([]int, nc)
	for c := range nc {
		w := len(res.Names[c])
		for i := range shown {
			w = max(w, len(cell(res, c, res.Order[i])))
		}
		widths[c] = w
	}
	var lines, head, rule []string
	for c := range nc {
		head = append(head, padRight(res.Names[c], widths[c]))
		rule = append(rule, strings.Repeat("-", widths[c]))
	}
	lines = append(lines, rtrim(strings.Join(head, " | ")), strings.Join(rule, "-+-"))
	for i := range shown {
		var cells []string
		for c := range nc {
			s := cell(res, c, res.Order[i])
			if res.IsText[c] {
				cells = append(cells, padRight(s, widths[c]))
			} else {
				cells = append(cells, padLeft(s, widths[c]))
			}
		}
		lines = append(lines, rtrim(strings.Join(cells, " | ")))
	}
	if n > maxShown {
		lines = append(lines, "...")
	}
	return append(lines, fmt.Sprintf("(%d rows)", n))
}

// cents as dollars with two decimals: 123456 -> "1234.56", 5 -> "0.05"
func dollars(cents int64) string {
	sign := ""
	v := cents
	if v < 0 {
		sign = "-"
		v = -v
	}
	return fmt.Sprintf("%s%d.%02d", sign, v/100, v%100)
}

func tableNamed(db *Db, name string) *Table { return db.Tables[findTable(db, name)] }

// Customers and revenue per region, computed with the table functions directly.
func regionReport(db *Db) []string {
	regions := []string{"north", "south", "east", "west", "center"}
	cities := tableNamed(db, "cities")
	customers := tableNamed(db, "customers")
	products := tableNamed(db, "products")
	orders := tableNamed(db, "orders")

	// city id -> region number
	cityRegion := map[int64]int{}
	cID := colIndex(cities, "id")
	cRegion := colIndex(cities, "region")
	for _, r := range liveRows(cities) {
		name := getText(cities, r, cRegion)
		for i, region := range regions {
			if region == name {
				cityRegion[getInt(cities, r, cID)] = i
			}
		}
	}

	// customer id -> region number, and customers per region
	custRegion := map[int64]int{}
	counts := make([]int, len(regions))
	kID := colIndex(customers, "id")
	kCity := colIndex(customers, "city")
	for _, r := range liveRows(customers) {
		city := getInt(customers, r, kCity)
		if reg, ok := cityRegion[city]; ok {
			custRegion[getInt(customers, r, kID)] = reg
			counts[reg]++
		}
	}

	// product id -> price
	price := map[int64]int64{}
	pID := colIndex(products, "id")
	pPrice := colIndex(products, "price")
	for _, r := range liveRows(products) {
		price[getInt(products, r, pID)] = getInt(products, r, pPrice)
	}

	revenue := make([]int64, len(regions))
	oCust := colIndex(orders, "cust")
	oProduct := colIndex(orders, "product")
	oQty := colIndex(orders, "qty")
	oStatus := colIndex(orders, "status")
	for _, r := range liveRows(orders) {
		if getText(orders, r, oStatus) == "returned" {
			continue
		}
		reg, ok1 := custRegion[getInt(orders, r, oCust)]
		p, ok2 := price[getInt(orders, r, oProduct)]
		if ok1 && ok2 {
			revenue[reg] += p * getInt(orders, r, oQty)
		}
	}

	lines := []string{"== report"}
	for i, region := range regions {
		lines = append(lines, fmt.Sprintf("%s: customers=%d revenue=%s", region, counts[i], dollars(revenue[i])))
	}
	return lines
}
