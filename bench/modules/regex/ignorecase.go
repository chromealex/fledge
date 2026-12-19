// Counts (?i)timeout|refused (regexp).
package main

import (
	"fmt"
	"os"
	"path/filepath"
	"regexp"
)

func main() {
	text, err := os.ReadFile(filepath.Join(os.Args[1], "log.txt"))
	if err != nil {
		panic(err)
	}
	re := regexp.MustCompile(`(?i)timeout|refused`)
	fmt.Println(len(re.FindAllIndex(text, -1)))
}
