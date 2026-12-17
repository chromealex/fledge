use crate::diag::Span;

#[derive(Clone, Debug, PartialEq)]
pub enum Ty {
    Int,
    Float,
    Bool,
    Str,
    Void,
    Arr(Box<Ty>),
    Map(Box<Ty>, Box<Ty>),
    Struct(usize),
    /// index, and how it is stored: 1 or 8 is an int of that many bytes, for an enum without any values;
    /// 0 is a pointer to a tag and the values
    Enum(usize, u8),
    /// type of an expression that already produced an error
    Err,
}

#[derive(Clone, Debug)]
pub enum TyEx {
    Name(String, Span),
    Arr(Box<TyEx>),
    /// key, key span, value
    Map(Box<TyEx>, Span, Box<TyEx>),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Op {
    Or, And, Eq, Ne, Lt, Le, Gt, Ge, BitOr, BitXor, BitAnd, Shl, Shr, Add, Sub, Mul, Div, Rem,
}
impl Op {
    pub fn is_cmp(self) -> bool {
        matches!(self, Op::Eq | Op::Ne | Op::Lt | Op::Le | Op::Gt | Op::Ge)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum B {
    Print, Str, Len, Push, Pop, Array, Int, Float, Sqrt, Floor, Slice, Chr,
    Args, ReadInput, ReadFile, WriteFile, FileExists, IsInt, IsFloat, Exit,
    Abs, Min, Max, Sort, SortBy, Split, Join, Find, Has, Get, Remove, Keys,
    Filter, Map, Any, All, Count, Sum, Range, Reverse, Unique, Contains, Replace, Trim, Upper, Lower,
    StartsWith, EndsWith, Copy,
}
pub const BUILTINS: &[(&str, B, usize)] = &[
    ("print", B::Print, 1), ("str", B::Str, 1), ("len", B::Len, 1), ("push", B::Push, 2),
    ("pop", B::Pop, 1), ("array", B::Array, 2), ("int", B::Int, 1), ("float", B::Float, 1),
    ("sqrt", B::Sqrt, 1), ("floor", B::Floor, 1), ("slice", B::Slice, 3), ("chr", B::Chr, 1),
    ("args", B::Args, 0), ("read_input", B::ReadInput, 0), ("read_file", B::ReadFile, 1), ("write_file", B::WriteFile, 2),
    ("file_exists", B::FileExists, 1), ("is_int", B::IsInt, 1), ("is_float", B::IsFloat, 1), ("exit", B::Exit, 1),
    ("abs", B::Abs, 1), ("min", B::Min, 2), ("max", B::Max, 2), ("sort", B::Sort, 1),
    ("sort_by", B::SortBy, 2), ("split", B::Split, 2), ("join", B::Join, 2), ("find", B::Find, 2),
    ("has", B::Has, 2), ("get", B::Get, 3), ("remove", B::Remove, 2), ("keys", B::Keys, 1),
    ("filter", B::Filter, 2), ("map", B::Map, 2), ("any", B::Any, 2), ("all", B::All, 2),
    ("count", B::Count, 2), ("sum", B::Sum, 1), ("range", B::Range, 2), ("reverse", B::Reverse, 1),
    ("unique", B::Unique, 1), ("contains", B::Contains, 2), ("replace", B::Replace, 3), ("trim", B::Trim, 1),
    ("upper", B::Upper, 1), ("lower", B::Lower, 1), ("starts_with", B::StartsWith, 2), ("ends_with", B::EndsWith, 2),
    ("copy", B::Copy, 1),
];

#[derive(Clone, Copy, Debug)]
pub enum Callee {
    Unresolved,
    /// written `x.f(...)`, with x as the first argument; always an error
    Method,
    User(usize),
    Builtin(B),
}

#[derive(Clone, Debug)]
pub struct Expr {
    pub k: EK,
    pub sp: Span,
    pub ty: Ty,
    /// written in ( ), which `sp` includes
    pub paren: bool,
    /// levels below this one, so the parser can refuse trees too deep to walk
    pub height: usize,
}
#[derive(Clone, Debug)]
pub struct Init {
    pub name: String,
    pub sp: Span,
    pub idx: usize,
    pub val: Expr,
}
#[derive(Clone, Debug)]
pub enum EK {
    Int(i64),
    Float(f64),
    Bool(bool),
    Str(String),
    Var(String, usize),
    Bin(Op, Box<Expr>, Box<Expr>),
    Neg(Box<Expr>),
    Not(Box<Expr>),
    /// `~x`; the checker rewrites it to `x ^ -1`, so backends never see it
    Inv(Box<Expr>),
    Call(String, Span, Vec<Expr>, Callee),
    Index(Box<Expr>, Box<Expr>),
    Field(Box<Expr>, String, Span, usize),
    Array(Vec<Expr>),
    Struct(String, Vec<Init>),
    Map(Vec<(Expr, Expr)>),
    /// a function name as the second argument of `sort_by`; set by the checker
    Func(usize),
    /// inline function: parameters as name, span and local id, then the body. After checking it
    /// stands only as the second argument of a built-in, also for a function given by name.
    Fun(Vec<(String, Span, usize)>, Box<Expr>),
    /// enum, variant and values; set by the checker
    Variant(usize, usize, Vec<Expr>),
    /// only as the whole value of a `let`, an assignment or a `return`
    Match(Box<Match>),
    /// already checked, in a program that has an error
    Known,
}

#[derive(Clone, Debug)]
pub struct Stmt {
    pub k: SK,
    pub sp: Span,
}
#[derive(Clone, Debug)]
pub enum SK {
    /// name, name span, `let`/`var` span, mutable, type, value, local id
    Let(String, Span, Span, bool, Option<TyEx>, Expr, usize),
    Assign(Expr, Option<Op>, Expr),
    Expr(Expr),
    If(Expr, Vec<Stmt>, Vec<Stmt>),
    While(Expr, Vec<Stmt>),
    For(String, Span, Expr, Expr, Vec<Stmt>, usize),
    /// `for x in items`: name, name span, array or str, body, local id
    Each(String, Span, Expr, Vec<Stmt>, usize),
    Return(Option<Expr>),
    Break,
    Continue,
    Assert(Expr),
    Match(Match),
}
#[derive(Clone, Debug)]
pub struct Match {
    pub on: Expr,
    pub arms: Vec<Arm>,
}
#[derive(Clone, Debug)]
pub struct Arm {
    pub pats: Vec<Pat>,
    pub body: Vec<Stmt>,
    /// The value of this arm. Without one in a match that gives a value, the end of `body` is never reached.
    pub value: Option<Expr>,
    /// with a comma that follows
    pub sp: Span,
    // filled in by the checker
    /// what the arm accepts: numbers (int, bool or tag) or strings
    pub keys: Vec<Key>,
    /// accepts all that is left
    pub rest: bool,
    /// position among the values of the variant in `keys`, and local id
    pub binds: Vec<(usize, usize)>,
}
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Key {
    Int(i64),
    Str(String),
}
#[derive(Clone, Debug)]
pub struct Pat {
    pub k: PK,
    pub sp: Span,
}
#[derive(Clone, Debug)]
pub enum PK {
    /// `_`
    Rest,
    Lit(Expr),
    /// enum, name with its span, and names for the values; `..` as a name stands for all values
    Name(Option<(String, Span)>, String, Span, Option<Vec<(String, Span)>>),
}

#[derive(Clone, Debug)]
pub struct Func {
    pub name: String,
    pub sp: Span,
    pub params: Vec<(String, Span, TyEx)>,
    pub ret: Option<TyEx>,
    pub body: Vec<Stmt>,
    pub is_test: bool,
    // filled in by the checker
    pub nparams: usize,
    pub locals: Vec<Ty>,
    pub ret_ty: Ty,
}
#[derive(Clone, Debug)]
pub struct Struct {
    pub name: String,
    pub sp: Span,
    pub fields: Vec<(String, Span, TyEx)>,
    pub tys: Vec<Ty>,
}
#[derive(Clone, Debug)]
pub struct Enum {
    pub name: String,
    pub sp: Span,
    pub variants: Vec<Variant>,
    /// names of the variants, with spaces in between
    pub names: String,
}
#[derive(Clone, Debug)]
pub struct Variant {
    pub name: String,
    pub sp: Span,
    pub args: Vec<TyEx>,
    pub tys: Vec<Ty>,
}
#[derive(Clone, Debug)]
pub struct Const {
    pub name: String,
    pub sp: Span,
    pub ty: Option<TyEx>,
    pub val: Expr,
}
#[derive(Clone, Debug, Default)]
pub struct Prog {
    /// the checker replaces every use by the value, so backends ignore these
    pub consts: Vec<Const>,
    pub funcs: Vec<Func>,
    pub structs: Vec<Struct>,
    pub enums: Vec<Enum>,
}

impl Ty {
    /// An enum without any values, which is just a number.
    pub fn is_plain_enum(&self) -> bool {
        matches!(self, Ty::Enum(_, 1 | 8))
    }
    /// Bytes per item of an array.
    pub fn size(&self) -> i64 {
        if matches!(self, Ty::Bool | Ty::Enum(_, 1)) { 1 } else { 8 }
    }
}

impl Expr {
    /// True when evaluating this cannot call user code or change the size of an array or map.
    pub fn is_simple(&self) -> bool {
        match &self.k {
            EK::Int(_) | EK::Float(_) | EK::Bool(_) | EK::Str(_) | EK::Var(..) => true,
            EK::Bin(_, l, r) | EK::Index(l, r) => l.is_simple() && r.is_simple(),
            EK::Neg(x) | EK::Not(x) | EK::Inv(x) | EK::Field(x, ..) => x.is_simple(),
            EK::Array(_) | EK::Struct(..) | EK::Map(_) | EK::Func(_) | EK::Match(_) | EK::Known => false,
            EK::Variant(_, _, a) => a.iter().all(|x| x.is_simple()),
            EK::Fun(_, body) => body.is_simple(),
            // a whitelist: a new built-in counts as harmful until it is added here
            EK::Call(_, _, a, Callee::Builtin(b)) => {
                matches!(
                    b,
                    B::Str | B::Len | B::Array | B::Int | B::Float | B::Sqrt | B::Floor | B::Slice | B::Chr
                        | B::Abs | B::Min | B::Max | B::Split | B::Join | B::Find | B::Has | B::Get | B::Keys
                        | B::Filter | B::Map | B::Any | B::All | B::Count | B::Sum | B::Range | B::Unique | B::Contains
                        | B::Replace | B::Trim | B::Upper | B::Lower | B::StartsWith | B::EndsWith | B::Copy
                        | B::Args | B::ReadInput | B::ReadFile | B::FileExists | B::IsInt | B::IsFloat
                ) && a.iter().all(|x| x.is_simple())
            }
            EK::Call(..) => false,
        }
    }
}
