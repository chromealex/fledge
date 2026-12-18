// 100,000 lookups of a row by its key; prints the sum of the ages found.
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
	st, err := db.Prepare("select age from users where id = ?")
	if err != nil {
		panic(err)
	}
	defer st.Close()
	var ages int64
	for i := int64(0); i < 100000; i++ {
		var age int64
		if err := st.QueryRow(1 + i*7919%200000).Scan(&age); err != nil {
			panic(err)
		}
		ages += age
	}
	fmt.Println(ages)
}
