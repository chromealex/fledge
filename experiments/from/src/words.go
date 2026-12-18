// Text statistics: counts words per document in goroutines, merges the counts, and reports.
package main

import (
	"errors"
	"fmt"
	"sort"
	"strings"
	"sync"
)

type Doc struct {
	Name string
	Text string
}

type Stats struct {
	Name    string
	Words   int
	Longest string
	Counts  map[string]int
}

var stop = map[string]bool{"the": true, "a": true, "and": true, "of": true, "to": true, "is": true}

func clean(w string) string {
	w = strings.ToLower(w)
	return strings.Trim(w, ".,;:!?\"'()")
}

func analyze(d Doc) (Stats, error) {
	if strings.TrimSpace(d.Text) == "" {
		return Stats{}, errors.New("empty document " + d.Name)
	}
	s := Stats{Name: d.Name, Counts: map[string]int{}}
	for _, raw := range strings.Fields(d.Text) {
		w := clean(raw)
		if w == "" {
			continue
		}
		s.Words++
		if len(w) > len(s.Longest) || (len(w) == len(s.Longest) && w < s.Longest) {
			s.Longest = w
		}
		if !stop[w] {
			s.Counts[w]++
		}
	}
	return s, nil
}

type pair struct {
	word  string
	count int
}

func top(counts map[string]int, n int) []pair {
	ps := make([]pair, 0, len(counts))
	for w, c := range counts {
		ps = append(ps, pair{w, c})
	}
	sort.Slice(ps, func(i, j int) bool {
		if ps[i].count != ps[j].count {
			return ps[i].count > ps[j].count
		}
		return ps[i].word < ps[j].word
	})
	if len(ps) > n {
		ps = ps[:n]
	}
	return ps
}

func main() {
	docs := []Doc{
		{"intro", "The quick brown fox jumps over the lazy dog. The dog sleeps."},
		{"empty", "   "},
		{"poem", "A fox, a dog, and a cat: the fox is quick; the cat is quicker!"},
		{"notes", "Remember to feed the cat. Remember the dog. Remember, remember."},
	}
	results := make([]Stats, len(docs))
	errs := make([]error, len(docs))
	var wg sync.WaitGroup
	for i, d := range docs {
		wg.Add(1)
		go func(i int, d Doc) {
			defer wg.Done()
			results[i], errs[i] = analyze(d)
		}(i, d)
	}
	wg.Wait()

	total := map[string]int{}
	words := 0
	for i := range docs {
		if errs[i] != nil {
			fmt.Println("skip:", errs[i])
			continue
		}
		s := results[i]
		words += s.Words
		fmt.Printf("%s: %d words, longest %q, distinct %d\n", s.Name, s.Words, s.Longest, len(s.Counts))
		for w, c := range s.Counts {
			total[w] += c
		}
	}
	fmt.Printf("all: %d words, %d distinct\n", words, len(total))
	for i, p := range top(total, 5) {
		fmt.Printf("%d. %s %d\n", i+1, p.word, p.count)
	}
	var once []string
	for w, c := range total {
		if c == 1 && strings.HasPrefix(w, "q") {
			once = append(once, w)
		}
	}
	sort.Strings(once)
	fmt.Println("rare q-words:", strings.Join(once, ", "))
}
