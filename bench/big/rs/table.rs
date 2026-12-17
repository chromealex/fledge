// Tables stored column by column, with indexes from a key to the ascending rows that hold it.
use std::collections::HashMap;

pub struct Column {
    pub name: String,
    pub is_text: bool,
    pub ints: Vec<i64>,     // used when the column holds integers
    pub texts: Vec<String>, // used when it holds text
}

// An index maps a key to the ascending list of live rows with that key.
pub struct Index {
    pub col: usize,
    pub is_text: bool,
    pub by_int: HashMap<i64, Vec<usize>>,
    pub by_text: HashMap<String, Vec<usize>>,
}

pub struct Table {
    pub name: String,
    pub cols: Vec<Column>,
    pub dead: Vec<bool>, // one flag per row number
    pub live: i32,       // number of rows that are not dead
    pub indexes: Vec<Index>,
}

pub struct Db {
    pub tables: Vec<Table>,
}

pub fn new_db() -> Db {
    Db { tables: Vec::new() }
}

pub fn new_table(name: &str) -> Table {
    Table { name: name.to_string(), cols: Vec::new(), dead: Vec::new(), live: 0, indexes: Vec::new() }
}

pub fn add_column(t: &mut Table, name: &str, is_text: bool) {
    t.cols.push(Column { name: name.to_string(), is_text, ints: Vec::new(), texts: Vec::new() });
}

// position of a table in the database
pub fn find_table(db: &Db, name: &str) -> Option<usize> {
    db.tables.iter().position(|t| t.name == name)
}

// position of a column
pub fn col_index(t: &Table, name: &str) -> Option<usize> {
    t.cols.iter().position(|c| c.name == name)
}

pub fn get_int(t: &Table, row: usize, col: usize) -> i64 {
    t.cols[col].ints[row]
}

pub fn get_text(t: &Table, row: usize, col: usize) -> &str {
    &t.cols[col].texts[row]
}

// all live row numbers, ascending
pub fn live_rows(t: &Table) -> Vec<usize> {
    let mut rows = Vec::new();
    for r in 0..t.dead.len() {
        if !t.dead[r] {
            rows.push(r);
        }
    }
    rows
}

// Appends a row. ints[i] is used for integer columns, texts[i] for text columns.
pub fn add_row(t: &mut Table, ints: &[i64], texts: &[String]) -> usize {
    let row = t.dead.len();
    for (i, c) in t.cols.iter_mut().enumerate() {
        if c.is_text {
            c.texts.push(texts[i].clone());
        } else {
            c.ints.push(ints[i]);
        }
    }
    t.dead.push(false);
    t.live += 1;
    for ix in &mut t.indexes {
        index_add(&t.cols, ix, row);
    }
    row
}

// ---- sorted row lists ----

// first position in the ascending list whose value is >= row
fn lower_bound(list: &[usize], row: usize) -> usize {
    let mut lo = 0;
    let mut hi = list.len();
    while lo < hi {
        let mid = (lo + hi) / 2;
        if list[mid] < row {
            lo = mid + 1;
        } else {
            hi = mid;
        }
    }
    lo
}

fn insert_sorted(list: &mut Vec<usize>, row: usize) {
    let n = list.len();
    if n == 0 || list[n - 1] < row {
        list.push(row);
        return;
    }
    let at = lower_bound(list, row);
    list.insert(at, row);
}

// removes row from the list; returns the new length
fn remove_sorted(list: &mut Vec<usize>, row: usize) -> usize {
    let at = lower_bound(list, row);
    if at >= list.len() || list[at] != row {
        return list.len();
    }
    list.remove(at);
    list.len()
}

// ---- indexes ----

// position of the index on a column in t.indexes
pub fn find_index(t: &Table, col: usize) -> Option<usize> {
    t.indexes.iter().position(|ix| ix.col == col)
}

fn index_add(cols: &[Column], ix: &mut Index, row: usize) {
    let c = &cols[ix.col];
    if ix.is_text {
        let k = &c.texts[row];
        match ix.by_text.get_mut(k) {
            Some(list) => insert_sorted(list, row),
            None => {
                ix.by_text.insert(k.clone(), vec![row]);
            }
        }
    } else {
        let k = c.ints[row];
        match ix.by_int.get_mut(&k) {
            Some(list) => insert_sorted(list, row),
            None => {
                ix.by_int.insert(k, vec![row]);
            }
        }
    }
}

fn index_remove(cols: &[Column], ix: &mut Index, row: usize) {
    let c = &cols[ix.col];
    if ix.is_text {
        let k = &c.texts[row];
        if let Some(list) = ix.by_text.get_mut(k) {
            if remove_sorted(list, row) == 0 {
                ix.by_text.remove(k);
            }
        }
    } else {
        let k = c.ints[row];
        if let Some(list) = ix.by_int.get_mut(&k) {
            if remove_sorted(list, row) == 0 {
                ix.by_int.remove(&k);
            }
        }
    }
}

// An index over the live rows of a column. Also used as the temporary hash table of a join.
pub fn build_index(t: &Table, col: usize) -> Index {
    let mut ix = Index { col, is_text: t.cols[col].is_text, by_int: HashMap::new(), by_text: HashMap::new() };
    for r in 0..t.dead.len() {
        if !t.dead[r] {
            index_add(&t.cols, &mut ix, r);
        }
    }
    ix
}

// Creates an index on a column; false if the column already has one.
pub fn create_index(t: &mut Table, col: usize) -> bool {
    if find_index(t, col).is_some() {
        return false;
    }
    let ix = build_index(t, col);
    t.indexes.push(ix);
    true
}

// The rows of an integer key; an empty list if there are none.
pub fn rows_of_int(ix: &Index, key: i64) -> &[usize] {
    match ix.by_int.get(&key) {
        Some(list) => list,
        None => &[],
    }
}

pub fn rows_of_text<'a>(ix: &'a Index, key: &str) -> &'a [usize] {
    match ix.by_text.get(key) {
        Some(list) => list,
        None => &[],
    }
}

// ---- changes ----

pub fn set_int(t: &mut Table, row: usize, col: usize, v: i64) {
    if t.cols[col].ints[row] == v {
        return;
    }
    let at = find_index(t, col);
    if let Some(a) = at {
        index_remove(&t.cols, &mut t.indexes[a], row);
    }
    t.cols[col].ints[row] = v;
    if let Some(a) = at {
        index_add(&t.cols, &mut t.indexes[a], row);
    }
}

pub fn set_text(t: &mut Table, row: usize, col: usize, v: &str) {
    if t.cols[col].texts[row] == v {
        return;
    }
    let at = find_index(t, col);
    if let Some(a) = at {
        index_remove(&t.cols, &mut t.indexes[a], row);
    }
    t.cols[col].texts[row] = v.to_string();
    if let Some(a) = at {
        index_add(&t.cols, &mut t.indexes[a], row);
    }
}

// Marks a row dead and takes it out of every index.
pub fn delete_row(t: &mut Table, row: usize) {
    if t.dead[row] {
        return;
    }
    for ix in &mut t.indexes {
        index_remove(&t.cols, ix, row);
    }
    t.dead[row] = true;
    t.live -= 1;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sorted_lists() {
        let mut a = vec![1, 4, 9];
        insert_sorted(&mut a, 5);
        insert_sorted(&mut a, 0);
        insert_sorted(&mut a, 12);
        assert_eq!(a, [0, 1, 4, 5, 9, 12]);
        assert_eq!(remove_sorted(&mut a, 4), 5);
        assert_eq!(remove_sorted(&mut a, 7), 5);
        assert_eq!(a[2], 5);
    }

    #[test]
    fn index_follows_changes() {
        let mut t = new_table("t");
        add_column(&mut t, "k", false);
        add_column(&mut t, "s", true);
        for i in 0..6 {
            add_row(&mut t, &[i % 2, 0], &[String::new(), "x".to_string()]);
        }
        assert!(create_index(&mut t, 0));
        assert!(!create_index(&mut t, 0));
        assert_eq!(rows_of_int(&t.indexes[0], 1).len(), 3);
        set_int(&mut t, 1, 0, 0);
        assert_eq!(rows_of_int(&t.indexes[0], 0).len(), 4);
        assert_eq!(rows_of_int(&t.indexes[0], 0)[1], 1);
        delete_row(&mut t, 2);
        assert_eq!(rows_of_int(&t.indexes[0], 0).len(), 3);
        assert_eq!(t.live, 5);
    }
}
