// Downloads URL N times with net/http and prints the bytes. Usage: download URL N
package main

import (
	"fmt"
	"io"
	"net/http"
	"os"
	"strconv"
)

func main() {
	n, _ := strconv.Atoi(os.Args[2])
	total := 0
	for i := 0; i < n; i++ {
		r, err := http.Get(os.Args[1])
		if err != nil {
			panic(err)
		}
		b, err := io.ReadAll(r.Body)
		r.Body.Close()
		if err != nil {
			panic(err)
		}
		total += len(b)
	}
	fmt.Println(total)
}
