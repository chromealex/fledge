// Masks e-mail addresses (regexp).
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
	re := regexp.MustCompile(`\w+@example\.com`)
	fmt.Println(len(re.ReplaceAllLiteral(text, []byte("<email>"))))
}
