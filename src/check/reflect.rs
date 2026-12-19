//! `reflect.id(T)`, `name(T)`, `fields(T)` and `types(T)` of the standard module reflect (spec/modules/reflect.md):
//! constants made from the types of the program. `encode` and `decode` are made by src/derive.rs.
use super::*;

impl Checker<'_> {
    /// `reflect.id(T)`, `name(T)`, `fields(T)` and `types(T)` of the standard module reflect: constants.
    pub(super) fn reflected(&mut self, e: &mut Expr) -> Option<Ty> {
        let EK::Call(n, _, a, Callee::Unresolved) = &e.k else { return None };
        let (file, f) = self.funcs.place(n)?;
        if !self.files.all[file].std || self.files.all[file].path != "reflect" || !["id", "name", "fields", "types"].contains(&f) {
            return None;
        }
        let (n, f, sp) = (n.clone(), f.to_string(), e.sp);
        let t = match (a.len(), a.first().and_then(type_of)) {
            (1, Some(t)) => self.ty(&t),
            _ => {
                self.err("FDG0006", sp, format!("`{n}` takes a type: {n}(Player)"));
                return Some(Ty::Err);
            }
        };
        if has_err(&t) {
            return Some(Ty::Err);
        }
        let text = |s: String| made(EK::Str(s), sp, Ty::Str);
        let list = |v: Vec<String>| made(EK::Array(v.into_iter().map(text).collect()), sp, Ty::Arr(Box::new(Ty::Str)));
        let parts: Option<(Vec<String>, Vec<String>)> = match &t {
            Ty::Struct(i) => Some(self.structs[*i].1.iter().map(|(n, t)| (n.clone(), self.name(t))).unzip()),
            Ty::Enum(i, _) if self.wraps.get(*i).is_none_or(|w| w.is_none()) => {
                Some(self.enums[*i].1.iter().map(|(n, ts)| (n.clone(), ts.iter().map(|t| self.name(t)).collect::<Vec<_>>().join(", "))).unzip())
            }
            _ => None,
        };
        let (k, ty) = match f.as_str() {
            "id" => {
                let mut h: u64 = 0xcbf29ce484222325;
                for b in self.shape(&t, &mut vec![]).bytes() {
                    h = (h ^ b as u64).wrapping_mul(0x100000001b3);
                }
                (EK::Int(h as i64 as i128), Ty::Long)
            }
            "name" => (EK::Str(self.declared(&t)), Ty::Str),
            _ => match parts {
                Some((names, tys)) => (list(if f == "fields" { names } else { tys }).k, Ty::Arr(Box::new(Ty::Str))),
                None => {
                    self.err("FDG0006", sp, format!("`{n}` needs a struct or an enum, not {}", self.name(&t)));
                    return Some(Ty::Err);
                }
            },
        };
        e.k = k;
        Some(ty)
    }
    /// The name of a type as its file declares it.
    fn declared(&self, t: &Ty) -> String {
        match t {
            Ty::Struct(i) => self.structs[*i].0.clone(),
            Ty::Enum(i, _) if self.wraps.get(*i).is_none_or(|w| w.is_none()) => self.enums[*i].0.clone(),
            t => self.name(t),
        }
    }
    /// A text that changes whenever the layout of `t` changes: names, fields and their types, also of the structs
    /// and enums inside it. The id of `t` is its hash.
    fn shape(&self, t: &Ty, seen: &mut Vec<Ty>) -> String {
        if seen.contains(t) {
            return self.declared(t);
        }
        match t {
            Ty::Arr(x) => format!("[{}]", self.shape(x, seen)),
            Ty::Map(k, v) => format!("{{{}:{}}}", self.shape(k, seen), self.shape(v, seen)),
            Ty::Struct(i) => {
                seen.push(t.clone());
                let f: Vec<String> = self.structs[*i].1.iter().map(|(n, t)| format!("{n}:{}", self.shape(t, seen))).collect();
                format!("{}{{{}}}", self.declared(t), f.join(","))
            }
            Ty::Enum(i, _) => {
                seen.push(t.clone());
                let v: Vec<String> = self.enums[*i].1.iter().map(|(n, ts)| format!("{n}({})", ts.iter().map(|t| self.shape(t, seen)).collect::<Vec<_>>().join(","))).collect();
                format!("{}({})", self.declared(t), v.join("|"))
            }
            t => self.name(t),
        }
    }
}
