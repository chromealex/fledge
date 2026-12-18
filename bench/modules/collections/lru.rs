// No LRU in std: a HashMap to slots of a doubly linked list in Vecs, the same design as the Fledge version
use std::collections::HashMap;

struct Lru {
    cap: usize,
    idx: HashMap<i32, usize>,
    keys: Vec<i32>,
    vals: Vec<i32>,
    prev: Vec<isize>,
    next: Vec<isize>,
    head: isize,
    tail: isize,
}

impl Lru {
    fn unlink(&mut self, i: usize) {
        let (p, n) = (self.prev[i], self.next[i]);
        if p >= 0 { self.next[p as usize] = n } else { self.head = n }
        if n >= 0 { self.prev[n as usize] = p } else { self.tail = p }
    }
    fn front(&mut self, i: usize) {
        self.prev[i] = -1;
        self.next[i] = self.head;
        if self.head >= 0 { self.prev[self.head as usize] = i as isize }
        self.head = i as isize;
        if self.tail < 0 { self.tail = i as isize }
    }
    fn get(&mut self, k: i32) -> Option<i32> {
        let i = *self.idx.get(&k)?;
        if self.head != i as isize {
            self.unlink(i);
            self.front(i);
        }
        Some(self.vals[i])
    }
    fn put(&mut self, k: i32, v: i32) {
        if let Some(&i) = self.idx.get(&k) {
            self.vals[i] = v;
            if self.head != i as isize {
                self.unlink(i);
                self.front(i);
            }
            return;
        }
        if self.idx.len() >= self.cap {
            let t = self.tail as usize;
            self.unlink(t);
            self.idx.remove(&self.keys[t]);
            self.keys[t] = k;
            self.vals[t] = v;
            self.idx.insert(k, t);
            self.front(t);
            return;
        }
        let j = self.keys.len();
        self.keys.push(k);
        self.vals.push(v);
        self.prev.push(-1);
        self.next.push(-1);
        self.idx.insert(k, j);
        self.front(j);
    }
}

fn main() {
    let mut l = Lru { cap: 50_000, idx: HashMap::new(), keys: vec![], vals: vec![], prev: vec![], next: vec![], head: -1, tail: -1 };
    let mut x: i64 = 1;
    let mut hits = 0;
    for i in 0..3_000_000 {
        x = x * 48271 % 2147483647;
        let k = (x % 100_000) as i32;
        if l.get(k).is_some() {
            hits += 1;
        } else {
            l.put(k, i);
        }
    }
    println!("{} {}", l.idx.len(), hits);
}
