// Reads all 200,000 rows of a table five times; prints the sums of ages, of name lengths and of scores.
package main

import (
	"database/sql"
	"fmt"
	"os"
	"path/filepath"

	_ "github.com/mattn/go-sqlite3"
)

func main() {
	db, err := sql.Open("sqlite3", filepath.Join(os.Args[1], "users.db"))
	if err != nil {
		panic(err)
	}
	defer db.Close()
	var ages, names int64
	var score float64
	for round := 0; round < 5; round++ {
		rows, err := db.Query("select id, name, age, score from users")
		if err != nil {
			panic(err)
		}
		for rows.Next() {
			var id, age int64
			var name string
			var s float64
			if err := rows.Scan(&id, &name, &age, &s); err != nil {
				panic(err)
			}
			names += int64(len(name))
			ages += age
			score += s
		}
		rows.Close()
	}
	fmt.Printf("%d\n%d\n%d\n", ages, names, int64(score))
}
