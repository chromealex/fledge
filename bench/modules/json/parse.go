// Parses 10 MB of JSON into values (encoding/json into any); prints the number of users, the sum of their ages and the number of tags.
package main

import (
	"encoding/json"
	"fmt"
	"os"
	"path/filepath"
)

func main() {
	data, err := os.ReadFile(filepath.Join(os.Args[1], "data.json"))
	if err != nil {
		panic(err)
	}
	var v any
	if err := json.Unmarshal(data, &v); err != nil {
		panic(err)
	}
	users := v.([]any)
	var ages int64
	tags := 0
	for _, u := range users {
		m := u.(map[string]any)
		ages += int64(m["age"].(float64))
		tags += len(m["tags"].([]any))
	}
	fmt.Println(len(users), ages, tags)
}
