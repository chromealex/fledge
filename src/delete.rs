//! `delete x` (spec/delete.md) for the backends: which types a program deletes.
//!
//! Every struct of such a type has `MARK` bytes behind its fields: `tn_hd` of src/runtime.c, a tag, the mark that
//! `delete` sets, and the address of the struct. Tag and address are the box of a `T?` that holds the struct, so
//! `some(x)` of such a type makes nothing (`tn_some`) and nothing is left over when the struct is freed. Each use of the
//! struct looks at the mark first (`tn_live`) and stops with FDG1035. The place of a deleted struct is used again only
//! for a struct of the same type, so an old reference never sees anything else.
//!
//! `delete xs` of an array or map gives back its data and leaves it empty (tn_del_arr, tn_del_map), so its uses need no
//! mark: the check of the index or key that they have anyway stops them. Arrays and maps of such a type are made by
//! tn_del_arr_new and tn_del_map_new, which use the headers of deleted ones again.
//!
//! Programs without `delete` have none of this.
use crate::ast::*;
use crate::fast::{blocks, exprs, parts};

/// Bytes behind the fields of a struct that the program deletes: `sizeof(tn_hd)`
pub const MARK: i64 = 16;
/// How many deleted structs of a type wait before the place of the oldest is used again, in all but release builds: a
/// use after `delete` finds a deleted struct there and not a new one.
pub const DELAY: i64 = 1000;

/// Sets `Struct::del` and `Prog::deleted`. After checking and before `values::decide`, which makes room for the mark.
pub fn mark(p: &mut Prog, frees: Option<fn(&mut Prog) -> Vec<usize>>) {
    if let Some(insert) = frees.filter(|_| std::env::var_os("FLEDGE_TEST_NO_LINEAR").is_none()) {
        for t in deleted(p) {
            if let Some(i) = struct_of(p, &t) {
                p.structs[i].del = true;
            }
        }
        let by_hand: Vec<bool> = p.structs.iter().map(|s| s.del).collect();
        for t in insert(p) {
            p.structs[t].own = !by_hand[t];
        }
    }
    for t in deleted(p) {
        let t = match &t {
            Ty::Enum(i, 0) => p.enums[*i].variants[0].tys[0].clone(), // T?
            _ => t,
        };
        match t {
            Ty::Struct(i) => p.structs[i].del = true,
            t => {
                if !p.deleted.contains(&t) {
                    p.deleted.push(t);
                }
            }
        }
    }
    for s in p.structs.iter_mut().filter(|s| s.del) {
        room(&mut s.at);
    }
}

/// What `delete` stands on, in the order of the functions, whatever thread looked at them: it gives the types their numbers
fn deleted(p: &Prog) -> Vec<Ty> {
    let found = crate::modules::parallel(p.funcs.iter().filter(|f| f.ext.is_none()).collect(), p.funcs.len() >= 64, |f| {
        let mut found = vec![];
        block(&f.body, &mut found);
        found
    });
    found.into_iter().flatten().collect()
}

fn struct_of(p: &Prog, t: &Ty) -> Option<usize> {
    match t {
        Ty::Struct(i) => Some(*i),
        Ty::Enum(i, 0) => struct_of(p, p.enums[*i].variants[0].tys.first()?),
        _ => None,
    }
}

/// Room for the mark behind the fields
pub fn room(l: &mut Layout) {
    l.size = (l.size + 7) / 8 * 8 + MARK;
    l.align = l.align.max(8);
}

fn block(b: &[Stmt], found: &mut Vec<Ty>) {
    for s in b {
        if let SK::Expr(Expr { k: EK::Call(_, _, a, Callee::Builtin(B::Delete)), .. }) = &s.k {
            found.push(a[0].ty.clone());
        }
        for (e, _) in exprs(s) {
            expr(e, found);
        }
        for b in blocks(s) {
            block(b, found);
        }
    }
}
/// An inline function is an expression, so a `delete` in it stands in the block of a match only
fn expr(e: &Expr, found: &mut Vec<Ty>) {
    if let EK::Call(_, _, a, Callee::Builtin(B::Delete)) = &e.k {
        found.push(a[0].ty.clone());
    }
    parts(e, &mut |x| expr(x, found));
}

impl Prog {
    /// Is variant `v` of enum `i` the `some` of a `T?` whose struct has room for the box (see above)?
    pub fn boxed_in(&self, i: usize, v: usize) -> bool {
        let e = &self.enums[i];
        v == 0 && e.names == "some none" && matches!(e.variants[0].tys[..], [Ty::Struct(s)] if self.structs[s].del)
    }
    pub fn has_delete(&self) -> bool {
        !self.deleted.is_empty() || self.structs.iter().any(|s| s.del)
    }
    /// The number of an array or map type that the program deletes: the kind of its places, after those of the structs
    pub fn deletes_data(&self, t: &Ty) -> Option<i64> {
        self.deleted.iter().position(|d| d == t).map(|i| (self.structs.len() + i) as i64)
    }
    /// The size of the boxes that hold the values of a map which the program deletes, or 0: they are in the map itself
    pub fn deletes_boxes(&self, t: &Ty) -> i64 {
        match t {
            Ty::Map(_, x) if self.is_value(x) && self.deletes_data(t).is_some() => crate::own::box_size(self, x),
            _ => 0,
        }
    }
    /// The struct that a `delete` of a value of type `t` frees, and whether `t` is a `T?`
    pub fn deletes_struct(&self, t: &Ty) -> (bool, usize) {
        match t {
            Ty::Struct(i) => (false, *i),
            Ty::Enum(i, 0) => (true, self.deletes_struct(&self.enums[*i].variants[0].tys[0]).1),
            _ => unreachable!("delete of {t:?}"),
        }
    }
    /// Where the mark of struct `i` starts, in compiled code and in the interpreters
    pub fn mark_at(&self, i: usize, compiled: bool) -> Option<i64> {
        let s = &self.structs[i];
        s.del.then(|| if compiled { s.vat.size } else { s.at.size } - MARK)
    }
}
