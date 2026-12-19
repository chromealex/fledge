// Counts IPv4 addresses with \b (regexp).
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
	re := regexp.MustCompile(`\b\d{1,3}\.\d{1,3}\.\d{1,3}\.\d{1,3}\b`)
	fmt.Println(len(re.FindAllIndex(text, -1)))
}
