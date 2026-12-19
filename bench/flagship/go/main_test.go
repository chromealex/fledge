package main

import "testing"

func TestTimes(t *testing.T) {
	for ts, want := range map[string]int64{"1970-01-01T00:00:00Z": 0, "2026-03-14T00:00:00Z": 1773446400, "2024-02-29T23:59:59Z": 1709251199} {
		if got, err := parseTS(ts); err != nil || got != want {
			t.Errorf("parseTS(%q) = %d, %v", ts, got, err)
		}
	}
	if _, err := parseTS("garbage"); err == nil {
		t.Error("garbage parsed")
	}
}

func TestRoutes(t *testing.T) {
	for in, want := range map[[2]string]string{{"GET", "/api/v1/users/42?x=1"}: "GET /api/v1/users/:id",
		{"PUT", "/cart/7/items/9"}: "PUT /cart/:id/items/:id", {"GET", "/"}: "GET /"} {
		if got := routeOf(in[0], in[1]); got != want {
			t.Errorf("routeOf(%v) = %q", in, got)
		}
	}
}

func TestPercentiles(t *testing.T) {
	ten := []int32{1, 2, 3, 4, 5, 6, 7, 8, 9, 10}
	if pct([]int32{}, 50) != 0 || pct([]int32{5}, 99) != 5 || pct(ten, 50) != 5 || pct(ten, 100) != 10 {
		t.Error("pct")
	}
}
