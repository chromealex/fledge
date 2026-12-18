// Reads 10 MB of JSON into structs and writes them back as compact JSON (encoding/json); prints its size in bytes.
package main

import (
	"encoding/json"
	"fmt"
	"os"
	"path/filepath"
)

type Address struct {
	City string `json:"city"`
	Zip  string `json:"zip"`
	Line string `json:"line"`
}

type User struct {
	ID      int64    `json:"id"`
	Name    string   `json:"name"`
	Email   string   `json:"email"`
	Age     int32    `json:"age"`
	Score   float64  `json:"score"`
	Active  bool     `json:"active"`
	Tags    []string `json:"tags"`
	Address Address  `json:"address"`
	Note    *string  `json:"note"`
}

func main() {
	data, err := os.ReadFile(filepath.Join(os.Args[1], "data.json"))
	if err != nil {
		panic(err)
	}
	var users []User
	if err := json.Unmarshal(data, &users); err != nil {
		panic(err)
	}
	out, err := json.Marshal(users)
	if err != nil {
		panic(err)
	}
	fmt.Println(len(out))
}
