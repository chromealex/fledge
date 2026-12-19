// 200,000 inserts with parameters in one transaction into a new database file; prints the count.
package main

import (
	"database/sql"
	"fmt"
	"os"
	"path/filepath"

	_ "github.com/mattn/go-sqlite3"
)

func main() {
	path := filepath.Join(os.Args[1], "insert-go.db")
	os.Remove(path)
	db, err := sql.Open("sqlite3", path)
	if err != nil {
		panic(err)
	}
	defer db.Close()
	if _, err := db.Exec("create table users(id integer primary key, name text not null, age int not null, score real not null)"); err != nil {
		panic(err)
	}
	tx, err := db.Begin()
	if err != nil {
		panic(err)
	}
	st, err := tx.Prepare("insert into users(name, age, score) values(?, ?, ?)")
	if err != nil {
		panic(err)
	}
	for i := int64(0); i < 200000; i++ {
		if _, err := st.Exec(fmt.Sprintf("user%d", i), 18+i%72, float64(i%10000)/100.0); err != nil {
			panic(err)
		}
	}
	st.Close()
	if err := tx.Commit(); err != nil {
		panic(err)
	}
	var n int64
	if err := db.QueryRow("select count(*) from users").Scan(&n); err != nil {
		panic(err)
	}
	fmt.Println(n)
}
