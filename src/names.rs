//! The names that each file sees: its own ones as they are, and those of the files it uses as `shapes.area`.
//! `Names` works like a HashMap from the point of view of the current file.
use crate::modules::Files;
use std::sync::OnceLock;
use std::collections::hash_map::Entry;
use std::hash::{BuildHasherDefault, Hasher};
use std::sync::Arc;

/// Names are looked up for nearly every word of a program, so this hash is simple and fast.
#[derive(Clone, Copy, Default)]
pub struct Quick(u64);
impl Hasher for Quick {
    fn write(&mut self, b: &[u8]) {
        for c in b.chunks(8) {
            let mut x = [0; 8];
            x[..c.len()].copy_from_slice(c);
            self.0 = (self.0.rotate_left(5) ^ u64::from_le_bytes(x)).wrapping_mul(0x517c_c1b7_2722_0a95);
        }
    }
    fn finish(&self) -> u64 {
        self.0 ^ self.0 >> 32
    }
}
/// Maps and sets of numbers (variables, addresses) that the analyses ask often
pub type Quickly = BuildHasherDefault<Quick>;
type HashMap<K, V> = std::collections::HashMap<K, V, BuildHasherDefault<Quick>>;

/// For each file, the names of the files it uses.
pub type Links = Arc<Vec<HashMap<String, usize>>>;

pub fn links(files: &Files) -> Links {
    Arc::new(files.all.iter().map(|f| f.uses.iter().filter_map(|u| Some((u.name.clone(), u.file?))).collect()).collect())
}

#[derive(Clone)]
pub struct Names<V> {
    all: Arc<Vec<HashMap<String, V>>>,
    links: Links,
    /// for each file, names that others do not find (see `hide`)
    own: Arc<Vec<HashMap<String, ()>>>,
    /// files that find these too: the standard modules
    all_seeing: Arc<Vec<bool>>,
    /// the current file
    at: usize,
    /// all visible names, once somebody asks
    seen: OnceLock<Vec<String>>,
    /// In a function of the shader prelude, which stands in the main file but sees no name of the program: its `min` is
    /// the built-in one, also if the program has one of its own.
    pub prelude: bool,
}
impl<V> Names<V> {
    pub fn new(links: &Links) -> Names<V> {
        Names { all: Arc::new(links.iter().map(|_| HashMap::default()).collect()), links: links.clone(), own: Arc::default(), all_seeing: Arc::default(), at: 0, seen: OnceLock::new(), prelude: false }
    }
    pub fn enter(&mut self, file: usize) {
        self.at = file;
        self.seen.take();
    }
    /// From now on only the files with `seeing` find these names of other files, by file and name.
    pub fn hide(&mut self, names: Vec<(usize, String)>, seeing: Vec<bool>) {
        let mut own: Vec<HashMap<String, ()>> = self.links.iter().map(|_| HashMap::default()).collect();
        names.into_iter().for_each(|(f, n)| _ = own[f].insert(n, ()));
        (self.own, self.all_seeing) = (Arc::new(own), Arc::new(seeing));
        self.seen.take();
    }
    /// Whether the current file does not find `n` of `file` because of `hide`.
    fn hidden(&self, file: usize, n: &str) -> bool {
        file != self.at && self.own.get(file).is_some_and(|o| o.contains_key(n)) && !self.all_seeing[self.at]
    }
    /// The file that has `n` if it is anywhere, and its name there.
    pub fn place<'n>(&self, n: &'n str) -> Option<(usize, &'n str)> {
        match n.split_once('.') {
            None => Some((self.at, n)),
            Some((m, x)) => Some((*self.links[self.at].get(m)?, x)),
        }
    }
    pub fn get(&self, n: &str) -> Option<&V> {
        let (f, n) = self.place(n)?;
        if self.hidden(f, n) || self.prelude && !crate::shader::everywhere(n) {
            return None;
        }
        // the vector types and their functions (src/shader/prelude.rs) are in the main file, for all files; the
        // function that copies a struct is in the file of the struct
        let everywhere = || match crate::shader::everywhere(n) {
            true if n.starts_with("shader_copy_") => self.all.iter().find_map(|x| x.get(n)),
            true if f > 0 => self.all[0].get(n),
            _ => None,
        };
        self.all[f].get(n).or_else(everywhere)
    }
    pub fn contains_key(&self, n: &str) -> bool {
        self.get(n).is_some()
    }
    pub fn keys(&self) -> std::slice::Iter<'_, String> {
        let all = || {
            let used = self.links[self.at].iter().flat_map(|(m, f)| self.all[*f].keys().filter(|n| !self.hidden(*f, n)).map(move |n| format!("{m}.{n}")));
            self.all[self.at].keys().cloned().chain(used).collect()
        };
        self.seen.get_or_init(all).iter()
    }
    pub fn iter(&self) -> impl Iterator<Item = (&String, &V)> {
        self.keys().map(|k| (k, self.get(k).unwrap()))
    }
    /// The name `n` of another file.
    pub fn of(&self, file: usize, n: &str) -> Option<&V> {
        self.all[file].get(n)
    }
    /// Does the current file itself have the name `n`?
    pub fn here(&self, n: &str) -> bool {
        self.all[self.at].contains_key(n)
    }
    // Only for the current file, and before `self` is cloned:
    fn own(&mut self) -> &mut HashMap<String, V> {
        self.seen.take();
        &mut Arc::get_mut(&mut self.all).expect("names change only before the checks of functions")[self.at]
    }
    pub fn insert(&mut self, n: String, v: V) -> Option<V> {
        self.own().insert(n, v)
    }
    pub fn get_mut(&mut self, n: &str) -> Option<&mut V> {
        self.own().get_mut(n)
    }
    pub fn entry(&mut self, n: String) -> Entry<'_, String, V> {
        self.own().entry(n)
    }
}

/// The enums that have a variant of some name. One without a file in front means all that are visible.
#[derive(Clone)]
pub struct Variants {
    names: Names<Vec<usize>>,
    short: OnceLock<HashMap<String, Vec<usize>>>,
}
impl Variants {
    pub fn new(links: &Links) -> Variants {
        Variants { names: Names::new(links), short: OnceLock::new() }
    }
    pub fn enter(&mut self, file: usize) {
        self.names.enter(file);
        self.short.take();
    }
    fn short(&self) -> &HashMap<String, Vec<usize>> {
        let (names, at) = (&self.names, self.names.at);
        self.short.get_or_init(|| {
            let mut all = names.all[at].clone();
            for f in names.links[at].values().filter(|f| **f != at) {
                for (n, of) in &names.all[*f] {
                    all.entry(n.clone()).or_default().extend(of);
                }
            }
            all.retain(|_, v| !v.is_empty());
            all.values_mut().for_each(|v| v.sort());
            all
        })
    }
    pub fn get(&self, n: &str) -> Option<&Vec<usize>> {
        if self.names.links[self.names.at].is_empty() {
            return self.names.get(n);
        }
        if !n.contains('.') {
            return self.short().get(n);
        }
        self.names.get(n)
    }
    pub fn contains_key(&self, n: &str) -> bool {
        self.get(n).is_some()
    }
    pub fn keys(&self) -> impl Iterator<Item = &String> {
        self.short().keys().chain(self.names.keys().filter(|n| n.contains('.')))
    }
    pub fn entry(&mut self, n: String) -> Entry<'_, String, Vec<usize>> {
        self.short.take();
        self.names.entry(n)
    }
}
