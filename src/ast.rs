use crate::diag::Span;
use std::sync::OnceLock;

#[derive(Clone, Debug, PartialEq, Eq, Hash, Default)]
pub enum Ty {
    /// 32 bits
    Int,
    Long,
    U64,
    I128,
    U128,
    Float,
    Bool,
    Str,
    /// a C pointer, from or for `extern fn`
    Ptr,
    /// `objc.id`: an Objective-C object that the region of the value owns (spec/modules/objc.md): a pointer at run time,
    /// released when the region that took it ends (a record in the arena, see tn_objc_take in runtime.c)
    Obj,
    #[default]
    Void,
    Arr(Box<Ty>),
    Map(Box<Ty>, Box<Ty>),
    Struct(usize),
    /// a function value: parameter types and result (Void for none). A pointer to the function and its captures.
    Fn(Vec<Ty>, Box<Ty>),
    /// index, and how it is stored: 1, 2 or 4 is an int of that many bytes, for an enum without any values;
    /// 0 is a pointer to a tag and the values
    Enum(usize, u8),
    // Only for stored data: array items, fields, values of enums and maps. Never the type of an expression
    // or a variable; reading one gives `val()`.
    I8,
    I16,
    U8,
    U16,
    U32,
    /// a 32-bit float: a value like Float, in a register of its own size (see spec/numbers.md)
    F32,
    /// a type parameter while a generic function is checked for itself: its number, and the constraints it
    /// has (bits of CONS). Never reaches a backend: instances replace it by real types.
    Param(usize, u8),
    /// a task, channel, mutex or atomic (spec/concurrency.md): kind (TASK, CHAN, MUTEX, ATOMIC) and what it
    /// holds (Void for `task` and `atomic`). For the backends src/conc.rs leaves only the kind, with Void, and makes a job
    /// graph and a shared_ptr a Ptr. The others count their references (`counted`).
    Handle(u8, Box<Ty>),
    /// type of an expression that already produced an error
    Err,
}
/// Operations of B::Conc, the same numbers as in tn_conc (src/runtime.c).
pub mod op {
    pub const PAR_FOR: i128 = 0;
    pub const PAR_LINES: i128 = 1;
    pub const NEW_SLOT: i128 = 2;
    pub const SPAWN: i128 = 3;
    pub const WAIT: i128 = 4;
    pub const JOIN_ALL: i128 = 5;
    pub const CHAN_NEW: i128 = 6;
    pub const SEND: i128 = 7;
    pub const RECV: i128 = 8;
    pub const RECV_ARR: i128 = 9;
    pub const CLOSE: i128 = 10;
    pub const ATOMIC_NEW: i128 = 11;
    pub const ATOMIC_ADD: i128 = 12;
    pub const ATOMIC_GET: i128 = 13;
    pub const ATOMIC_SET: i128 = 14;
    pub const ATOMIC_CAS: i128 = 15;
    pub const MUTEX_NEW: i128 = 16;
    pub const LOCK: i128 = 17;
    pub const UNLOCK: i128 = 18;
    /// whether `parallel { }` runs as plain code here, being nested deeper than the runtime splits
    pub const DEEP: i128 = 19;
    /// freeze(x): a deep copy in read-only memory, which threads share without copies
    pub const FREEZE: i128 = 20;
    /// atomics(n) and the operations on item i of it (the atomic_ names with an index)
    pub const ATOMICS_NEW: i128 = 21;
    pub const ATOMICS_ADD: i128 = 22;
    pub const ATOMICS_GET: i128 = 23;
    pub const ATOMICS_SET: i128 = 24;
    pub const ATOMICS_CAS: i128 = 25;
    /// len of atomics or of a ring
    pub const LEN: i128 = 26;
    pub const RING_NEW: i128 = 27;
    pub const RING_PUSH: i128 = 28;
    pub const RING_POP: i128 = 29;
    pub const RING_READ: i128 = 30;
    pub const RING_WRITE: i128 = 31;
    pub const GRAPH_NEW: i128 = 32;
    pub const JOB: i128 = 33;
    pub const RUN: i128 = 34;
    /// send of a value that the sender does not use any more: arrays of plain items give their data (src/conc.rs)
    pub const SEND_MOVE: i128 = 35;
    /// two arrays with the same data (slots of `parallel for` into arrays that are not fresh)
    pub const SAME: i128 = 36;
    /// a copy of a function value, with all that it captured, for C code that calls it on other threads
    pub const HAND: i128 = 37;
    /// stops when a struct stands twice in items a to b-1 of an array (FDG1034)
    pub const DISTINCT: i128 = 38;
    pub const CANCEL: i128 = 39;
    pub const CANCELLED: i128 = 40;
    /// stops when two parts of a range would fill the same row (FDG1034)
    pub const DISTINCT_ROWS: i128 = 41;
    /// send an int, long or u64 in the value argument
    pub const SEND_INT: i128 = 42;
    /// next int for a channel loop, or INT64_MAX when closed and empty
    pub const NEXT_INT: i128 = 43;
    /// built-ins of the program, by name, and how many arguments they take
    pub const NAMES: &[(&str, i128, usize)] = &[
        ("wait", WAIT, 1), ("channel", CHAN_NEW, 1), ("send", SEND, 2), ("receive", RECV, 1), ("close", CLOSE, 1),
        ("atomic", ATOMIC_NEW, 1), ("atomic_add", ATOMIC_ADD, 2), ("atomic_get", ATOMIC_GET, 1), ("atomic_set", ATOMIC_SET, 2),
        ("atomic_cas", ATOMIC_CAS, 3), ("mutex", MUTEX_NEW, 1),
        ("freeze", FREEZE, 1), ("atomics", ATOMICS_NEW, 1), ("ring", RING_NEW, 1), ("ring_push", RING_PUSH, 2),
        ("ring_pop", RING_POP, 1), ("ring_read", RING_READ, 2), ("ring_write", RING_WRITE, 2), ("graph", GRAPH_NEW, 0),
        ("job", JOB, 2), ("run", RUN, 1), ("cancel", CANCEL, 1), ("cancelled", CANCELLED, 0),
    ];
}
pub const TASK: u8 = 0;
pub const CHAN: u8 = 1;
pub const MUTEX: u8 = 2;
pub const ATOMIC: u8 = 3;
/// atomics: an array of atomic longs
pub const ATOMICS: u8 = 4;
/// ring[T]: a fixed queue of plain values that never allocates or locks
pub const RING: u8 = 5;
/// graph: jobs that run together, each after those it depends on
pub const GRAPH: u8 = 6;
/// A nominal handle from a thread-safe C library. Its type argument identifies the library's tag.
pub const SHARED_PTR: u8 = 7;

/// Constraints of type parameters, see spec/generics.md: name, bits it gives, the types that have it.
pub const EQ: u8 = 1;
pub const ORD: u8 = 2;
pub const NUM: u8 = 4;
pub const KEY: u8 = 8;
pub const CONS: &[(&str, u8, &str)] = &[
    ("eq", EQ, "numbers, bool, str and enums without values"),
    ("ord", ORD | EQ, "numbers and str"),
    ("num", NUM | ORD | EQ, "int, long, u64, i128, u128 and f64"),
    ("key", KEY | EQ, "int, long, u64, str and enums without values"),
];
/// A type parameter of a generic function or struct: name, span, and its constraints as written.
#[derive(Clone, Debug, Default)]
pub struct TParam {
    pub name: String,
    pub sp: Span,
    pub cons: Vec<(String, Span)>,
    /// the interfaces among `cons` (indices in Prog::ifaces), found by the checker
    pub ifs: Vec<usize>,
}

#[derive(Clone, Debug)]
pub enum TyEx {
    Name(String, Span),
    Arr(Box<TyEx>),
    /// key, key span, value
    Map(Box<TyEx>, Span, Box<TyEx>),
    /// `T?`, and the span of all of it
    Opt(Box<TyEx>, Span),
    /// `T!E`: the value (none for `!E` alone, which gives nothing), the error (none for a str), the span
    Res(Option<Box<TyEx>>, Option<Box<TyEx>>, Span),
    /// `fn(int, str) -> bool`; no result for none
    Fn(Vec<TyEx>, Option<Box<TyEx>>),
    /// a generic struct with its type arguments: `Pair[int, str]`
    Gen(String, Span, Vec<TyEx>),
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
    Print, Str, Len, Push, Pop, Array, Int, Long, U64, I128, U128, Float, F32, Sqrt, Floor, Slice, Chr,
    Args, ReadInput, ReadFile, WriteFile, FileExists, IsInt, IsLong, IsFloat, Exit,
    /// `snap(name, x)`; the checker makes it (name, text of x, place of the snapshot file), see tn_snap
    Snap,
    Abs, Min, Max, Sort, SortBy, Split, Join, Find, Has, Get, Remove, Keys,
    Filter, Map, Any, All, Count, Sum, Range, Reverse, Unique, Contains, Replace, Trim, Upper, Lower,
    StartsWith, EndsWith, Copy, Insert, Hash,
    /// `delete x`: frees one struct, array or map (spec/delete.md); always the whole of an `SK::Expr`. Not a name the
    /// program can call
    Delete,
    /// stops with an unhandled error and its message; not a name the program can call
    Unhandled,
    /// the address of the module-level variables (a struct, see `Prog::globals`), which the runtime allocates once
    /// with zeros (`tn_globals`); made by the checker for each use of a global, never written by the program
    Globals,
    /// a `requires`, `ensures` or `invariant` clause is false (FDG1028); made by src/contracts.rs with the
    /// name `?contract`, which the checker turns into one str argument: the message
    Contract,
    /// `?line(n, x)`: x, after telling the runtime that a call of a function with `requires` starts at line n;
    /// `?call_line()`: that line, taken at the start of such a function (0 if unknown). See src/contracts.rs.
    Line,
    CallLine,
    /// threads (spec/concurrency.md): the first argument is the operation (an int literal, see src/conc.rs), the
    /// others are ints and addresses. Calls tn_conc of the runtime; its result is a long or an address.
    Conc,
    /// the low bits of an integer as another integer type: (x, kind of that type); never stops. Made by src/wrap.rs
    /// for `unchecked`, see `wrapped`
    Wrap,
    /// (operation, a, b): arithmetic that stops with FDG1017 when the result does not fit in the type of the call.
    /// Made by src/wrap.rs for `checked`, see CK_ADD
    Checked,
}
/// Operations of B::Checked; CK_CONV has one operand, an integer of another type.
pub const CK_ADD: i128 = 0;
pub const CK_SUB: i128 = 1;
pub const CK_MUL: i128 = 2;
pub const CK_ABS: i128 = 3;
pub const CK_CONV: i128 = 4;
pub const BUILTINS: &[(&str, B, usize)] = &[
    ("print", B::Print, 1), ("str", B::Str, 1), ("len", B::Len, 1), ("push", B::Push, 2),
    ("pop", B::Pop, 1), ("array", B::Array, 2), ("int", B::Int, 1), ("f64", B::Float, 1),
    ("long", B::Long, 1), ("u64", B::U64, 1), ("i128", B::I128, 1), ("u128", B::U128, 1), ("is_long", B::IsLong, 1),
    ("sqrt", B::Sqrt, 1), ("floor", B::Floor, 1), ("slice", B::Slice, 3), ("chr", B::Chr, 1),
    ("args", B::Args, 0), ("read_input", B::ReadInput, 0), ("read_file", B::ReadFile, 1), ("write_file", B::WriteFile, 2),
    ("file_exists", B::FileExists, 1), ("is_int", B::IsInt, 1), ("is_f64", B::IsFloat, 1), ("exit", B::Exit, 1),
    ("snap", B::Snap, 2),
    ("abs", B::Abs, 1), ("min", B::Min, 2), ("max", B::Max, 2), ("sort", B::Sort, 1),
    ("sort_by", B::SortBy, 2), ("split", B::Split, 2), ("join", B::Join, 2), ("find", B::Find, 2),
    ("has", B::Has, 2), ("get", B::Get, 3), ("remove", B::Remove, 2), ("keys", B::Keys, 1),
    ("filter", B::Filter, 2), ("map", B::Map, 2), ("any", B::Any, 2), ("all", B::All, 2),
    ("count", B::Count, 2), ("sum", B::Sum, 1), ("range", B::Range, 2), ("reverse", B::Reverse, 1),
    ("unique", B::Unique, 1), ("contains", B::Contains, 2), ("replace", B::Replace, 3), ("trim", B::Trim, 1),
    ("upper", B::Upper, 1), ("lower", B::Lower, 1), ("starts_with", B::StartsWith, 2), ("ends_with", B::EndsWith, 2),
    ("copy", B::Copy, 1), ("insert", B::Insert, 3), ("hash", B::Hash, 1),
    // conversions by the synonyms of type names, see check::TYPE_NAMES
    ("i32", B::Int, 1), ("i64", B::Long, 1), ("ulong", B::U64, 1), ("double", B::Float, 1), ("float", B::F32, 1), ("f32", B::F32, 1),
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
    /// smallest and largest value, for an int or long; set by the checker, so that backends can leave out checks
    pub rg: Rg,
}
pub type Rg = (i64, i64);
pub const ANY: Rg = (i64::MIN, i64::MAX);
#[derive(Clone, Debug)]
pub struct Init {
    pub name: String,
    pub sp: Span,
    pub idx: usize,
    pub val: Expr,
}
/// see EK::Closure
pub const LAMBDA: usize = usize::MAX;
#[derive(Clone, Debug)]
pub enum EK {
    /// the bits for a u128
    Int(i128),
    /// above the largest i128; the checker makes it an Int
    Huge(u128),
    /// an int that becomes the wider type of this expression; set by the checker
    Widen(Box<Expr>),
    Float(f64),
    Bool(bool),
    Str(String),
    Var(String, usize),
    Bin(Op, Box<Expr>, Box<Expr>),
    Neg(Box<Expr>),
    Not(Box<Expr>),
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
    /// a function value made by the checker from an inline function or the name of a function: the function that
    /// runs, and the values it captures, in the order of `Func::env`
    /// Before `lift`, with the function LAMBDA: the checked EK::Fun, and the first and the end of its local ids.
    Closure(usize, Vec<Expr>),
    /// captured value at this offset of the closure, which is the first parameter of the current function
    Cap(Box<Expr>, i32),
    /// call of a function value
    CallFn(Box<Expr>, Vec<Expr>),
    /// a string with values in it: the texts and values in order; an empty one stands for `{}`. The checker
    /// turns it into `+` and `str()`.
    Fmt(Vec<Expr>),
    /// enum, variant and values; set by the checker
    Variant(usize, usize, Vec<Expr>),
    /// only as the whole value of a `let`, an assignment or a `return`
    Match(Box<Match>),
    /// already checked, in a program that has an error
    Known,
    /// type arguments written for a call or struct literal: `first[int](a)`, `Pair[int, str] { ... }`.
    /// The checker removes it.
    Generic(Vec<TyEx>, Box<Expr>),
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
    /// `parallel` and `lock` (spec/concurrency.md); src/conc.rs turns them into other statements before the backends
    Conc(Box<Conc>),
}
/// The name of the local that holds the stream of `for r in q` (src/check/stream.rs); programs cannot write it.
pub const STREAM: &str = "for q";
impl SK {
    /// The parts of a checked loop over a stream: the stream, the loop variable's arm, and the statements themselves.
    pub fn stream(&self) -> Option<(&Expr, &Arm, &[Stmt])> {
        let SK::If(_, b, _) = self else { return None };
        match (b.first().map(|s| &s.k), b.get(1).map(|s| &s.k)) {
            (Some(SK::Let(n, .., q, _)), Some(SK::While(_, w))) if n == STREAM => match &w[0].k {
                SK::Match(m) => Some((q, &m.arms[0], b)),
                _ => None,
            },
            _ => None,
        }
    }
}
/// A `parallel for` whose parts change their own structs or rows (src/check/items.rs, src/check/conc.rs): the
/// local id of the array and the place of one `es[i]` (none in `for e in es`), and the name of the array.
pub type Own = (Option<(usize, Span)>, String);
/// A statement of spec/concurrency.md.
#[derive(Clone, Debug)]
pub enum Conc {
    /// `parallel for i in a..b { }` (`items` None) or `parallel for x in items { }` (`b` is the items, `a` unused).
    /// Filled in by the checker: local id of the variable, the end of the local ids of the body, the outside
    /// variables that are sums; `keeps`: what src/check/shared.rs saw its parts store in memory from outside, with the
    /// bits of `part_stores` (src/check/conc.rs), and src/conc.rs takes it together with that.
    For { name: String, nsp: Span, a: Expr, b: Expr, each: bool, body: Vec<Stmt>, id: usize, end: usize, sums: Vec<usize>, keeps: OnceLock<u8>, own: OnceLock<Own> },
    /// `parallel { }`: its lines, each a `let` (with the local id) or a call, and the local ids each line makes
    Block { lines: Vec<Line>, keeps: OnceLock<u8> },
    /// `lock m as s { }`, with the local id of s
    Lock { m: Expr, name: String, nsp: Span, body: Vec<Stmt>, id: usize },
}
#[derive(Clone, Debug)]
pub struct Line {
    pub name: Option<(String, Span)>,
    pub ty: Option<TyEx>,
    pub e: Expr,
    pub sp: Span,
    /// local id of the name, and the first and the end of the local ids made in the expression
    pub id: usize,
    pub start: usize,
    pub end: usize,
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
    /// for `extern fn`, which has no body
    pub ext: Option<Ext>,
    // filled in by the checker
    pub nparams: usize,
    pub locals: Vec<Ty>,
    pub ret_ty: Ty,
    /// of a function made from an inline function: where its captured values are, behind the address of the code
    pub env: Layout,
    /// what its body has, see `has`; 0: not known
    pub has: u8,
}
/// For `Func::has`. The checker sets them, so that later passes look only into the functions that have such code.
pub mod has {
    pub const KNOWN: u8 = 1;
    /// an index or a slice, also of a vector
    pub const INDEX: u8 = 2;
    /// a clause of a contract
    pub const CONTRACT: u8 = 4;
    /// an inline function, which src/lift.rs makes a function of its own
    pub const INLINE: u8 = 8;
    /// parallel code or stream loops, for src/conc.rs
    pub const CONC: u8 = 16;
    /// an assignment to a field or an item, or a call that changes a vector in place
    pub const STORE: u8 = 32;
    /// something its caller can see may be another after a call (values.rs, `changes`); set after all other passes
    pub const CHANGES: u8 = 64;
}
impl Func {
    /// May its body have one of these (`has`)?
    pub fn may(&self, what: u8) -> bool {
        self.ext.is_none() && (self.has & has::KNOWN == 0 || self.has & what != 0)
    }
    /// May a call change something that its caller can see?
    pub fn changes(&self) -> bool {
        self.has & has::KNOWN == 0 || self.has & has::CHANGES != 0
    }
}
/// A C function: its symbol, and the types C sees, filled in by the checker. Parameters of the Fledge function
/// have their `val()`; a `[T]` gives C the address of the items, a `str` a copy that ends in a zero byte.
#[derive(Clone, Debug, Default)]
pub struct Ext {
    pub sym: String,
    pub params: Vec<Ty>,
    pub ret: Ty,
    /// the str parameters whose length comes as the next parameter (src/check.rs, see `inline::in_place`)
    pub sized: Vec<bool>,
    /// `ret` is a struct that C returns by value, laid out as C lays out its fields (src/cret.rs, spec/interop.md);
    /// in a standard module or an embedded host a struct is the address of its fields instead
    pub by_value: bool,
}
/// What `link` lines and standard modules need from C, for the backends.
#[derive(Clone, Debug, Default)]
pub struct Native {
    /// libraries, as in `-lz`
    pub libs: Vec<String>,
    /// C files of the program, as full paths
    pub cfiles: Vec<String>,
    /// standard modules used, whose C code is in the runtime
    pub std: Vec<String>,
    /// JavaScript modules of `link "x.js"` (spec/interop.md): the name the glue imports them by, and their text
    pub js: Vec<(String, String)>,
    /// `extern fn` symbols that those modules export: wasm imports that the generated glue gives
    pub js_syms: Vec<String>,
}

/// The name of the attribute that holds the N of a field `[T; N]` (a program cannot write it).
pub const FIXED: &str = "?fixed";
#[derive(Clone, Debug)]
pub struct Struct {
    pub name: String,
    pub sp: Span,
    pub fields: Vec<(String, Span, TyEx)>,
    pub tys: Vec<Ty>,
    pub at: Layout,
    /// a value struct (spec/values.md, src/values.rs): compiled code passes and stores it by value
    pub value: bool,
    /// where the fields are in compiled code, which stores value structs in place; else the same as `at`
    pub vat: Layout,
    /// written `value struct`: a copy is made where it is stored, and only `var`s and items change (spec/values.md)
    pub by_value: bool,
    /// `@c struct`: fields in the order written, placed as C places them (spec/export.md)
    pub c: bool,
    /// the program deletes values of this type (src/delete.rs): each has a mark behind its fields
    pub del: bool,
    /// all deletes of this type were put in by the compiler (src/linear.rs); `del` is set too
    pub own: bool,
}
#[derive(Clone, Debug)]
pub struct Enum {
    pub name: String,
    pub sp: Span,
    pub variants: Vec<Variant>,
    /// names of the variants, with spaces in between
    pub names: String,
    /// kept as a value in compiled code: a tag and the values of all variants side by side (spec/values.md)
    pub value: bool,
    /// size and alignment of a value enum; the values of each variant are at its `vat` there, the tag at 0
    pub vat: Layout,
}
#[derive(Clone, Debug)]
pub struct Variant {
    pub name: String,
    pub sp: Span,
    pub args: Vec<TyEx>,
    pub tys: Vec<Ty>,
    pub at: Layout,
    /// as `Struct::vat`
    pub vat: Layout,
}
/// Where the fields of a struct or the values of a variant are, in bytes.
#[derive(Clone, Debug, Default)]
pub struct Layout {
    pub off: Vec<i32>,
    /// fields by position in memory
    pub order: Vec<usize>,
    pub size: i64,
    /// the largest alignment of a field, at least 1
    pub align: i64,
}
impl Layout {
    /// Places `tys` behind the first `start` bytes, large ones first unless a smaller one fills a gap. C places
    /// fields in this order the same way.
    pub fn new(tys: &[Ty], start: i64) -> Layout {
        let mut l = Layout { off: vec![0; tys.len()], order: vec![], size: start, align: 1 };
        // per size, the fields that are left, last one first
        let mut left: [Vec<usize>; 5] = Default::default();
        for (i, t) in tys.iter().enumerate().rev() {
            left[t.size().trailing_zeros() as usize].push(i);
        }
        while l.order.len() < tys.len() {
            let pad = |k: usize| (1i64 << k.min(3)) - 1; // nothing needs more than 8
            let gap = |k: usize| -l.size & pad(k);
            let k = (0..5).rev().filter(|k| !left[*k].is_empty()).min_by_key(|k| gap(*k)).unwrap();
            let i = left[k].pop().unwrap();
            let at = l.size + gap(k);
            l.off[i] = at as i32;
            l.size = at + (1 << k);
            l.align = l.align.max(1 << k.min(3));
            l.order.push(i);
        }
        l
    }
    /// Fields of these types as C places them in a struct, in this order (`@c struct`).
    pub fn c(tys: &[Ty]) -> Layout {
        Layout::placed(&tys.iter().map(|t| (t.size(), t.size().min(8))).collect::<Vec<_>>(), 0, true)
    }
    /// Places fields of these sizes and alignments behind the first `start` bytes: the most aligned first, so that
    /// C, which keeps the order, places them the same way. The size is rounded up to the alignment, as sizeof.
    pub fn sized(f: &[(i64, i64)], start: i64) -> Layout {
        Layout::placed(f, start, false)
    }
    /// As `sized`, or with `c` in the order given, as C places the fields of a struct.
    pub fn placed(f: &[(i64, i64)], start: i64, c: bool) -> Layout {
        let mut order: Vec<usize> = (0..f.len()).collect();
        if !c {
            order.sort_by_key(|i| -f[*i].1);
        }
        let mut l = Layout { off: vec![0; f.len()], order, size: start, align: 1 };
        for i in l.order.clone() {
            let (size, align) = f[i];
            let at = (l.size + align - 1) / align * align;
            l.off[i] = at as i32;
            l.size = at + size;
            l.align = l.align.max(align);
        }
        l.size = (l.size + l.align - 1) / l.align * l.align;
        l
    }
}
#[derive(Clone, Debug)]
pub struct Const {
    pub name: String,
    pub sp: Span,
    pub ty: Option<TyEx>,
    pub val: Expr,
}
/// A module-level variable: `var hits = 0` or `let table = make()` outside functions (spec/globals.md).
#[derive(Clone, Debug)]
pub struct Global {
    pub name: String,
    pub sp: Span,
    pub ty: Option<TyEx>,
    pub val: Expr,
    pub mutable: bool,
    /// `const DISK = [vec2(0.0, 1.0), ...]`: set once as a `let`, of constant items, and the program only reads it
    pub table: bool,
}
#[derive(Clone, Debug, Default)]
pub struct Prog {
    /// the file of each function, for hot reload, as functions of two files may have the same name: empty for the main
    /// file, `std:NAME` for a standard module, else its path
    pub homes: Vec<std::sync::Arc<str>>,
    /// the checker replaces every use by the value, so backends ignore these
    pub consts: Vec<Const>,
    pub funcs: Vec<Func>,
    pub structs: Vec<Struct>,
    pub enums: Vec<Enum>,
    /// `link "z"` and `link "tiny.c"` lines, as written
    pub links: Vec<(String, Span)>,
    /// Places of explicit `link "..." threadsafe` declarations.
    pub threadsafe_links: Vec<Span>,
    /// set from `links` when the program is complete
    pub native: Native,
    /// for runtime errors: first line and name of each file, see `tn_set_files`; empty for a single file
    pub files: String,
    /// the standard modules in it: name, and where the text of each starts and ends
    pub std: Vec<(String, usize, usize)>,
    /// generic functions and structs as written; the checker adds an instance per list of type arguments to
    /// `funcs` and `structs`, and backends ignore these
    pub gfuncs: Vec<(Vec<TParam>, Func)>,
    pub gstructs: Vec<(Vec<TParam>, Struct)>,
    /// `@vertex`, `@location(0)` and others of shaders: spec/shaders.md
    pub attrs: Vec<Attr>,
    /// what the program may do (src/caps.rs), for `tn_caps_set`; None: everything
    pub caps: Option<String>,
    /// module-level variables; the checker makes them the fields of one struct (`GLOBALS`) and their
    /// initialisers the body of a function that `main` and each test call first
    pub globals: Vec<Global>,
    /// `requires`, `ensures` and struct `invariant` clauses; src/contracts.rs turns them into code before checking
    pub contracts: Vec<Clause>,
    /// `interface` and `impl` items (spec/interfaces.md); src/iface.rs adds what they need before checking
    pub ifaces: Vec<Iface>,
    pub impls: Vec<Impl>,
    /// `checked` and `unchecked` (src/wrap.rs)
    pub modes: Vec<Mode>,
    /// the types of arrays and maps that a `delete` of the program frees; structs have `Struct::del` (src/delete.rs)
    pub deleted: Vec<Ty>,
    /// what values of a type can hold, for src/own.rs
    pub reach: Reach,
}
/// Names of the types that a value of a type can hold or be, and whether there may be others: kept, as src/own.rs asks for each store.
/// It counts for so many structs and enums; a copy of a program starts without.
#[derive(Debug, Default)]
pub struct Reach(pub std::sync::RwLock<(usize, usize, Reached)>);
type Reached = std::collections::HashMap<Ty, std::sync::Arc<(std::collections::HashSet<String>, bool)>>;
impl Clone for Reach {
    fn clone(&self) -> Self {
        Reach::default()
    }
}
/// The text of a block `checked { }` or `unchecked { }` or of an expression `checked(x)`, with the word.
#[derive(Clone, Copy, Debug)]
pub struct Mode {
    pub sp: Span,
    pub checked: bool,
    /// it changes nothing: a program without it does the same. Set by the checker in code that it has seen
    pub idle: bool,
}
pub const REQUIRES: u8 = 0;
pub const ENSURES: u8 = 1;
pub const INVARIANT: u8 = 2;
/// A contract clause (spec/contracts.md): REQUIRES, ENSURES or INVARIANT, the condition, the place of the
/// whole clause, and the name span of its function or struct.
#[derive(Clone, Debug)]
pub struct Clause {
    pub kind: u8,
    pub e: Expr,
    pub sp: Span,
    pub on: Span,
}
/// The name of the struct of module-level variables; a digit at the start keeps it apart from user names.
pub const GLOBALS: &str = "0globals";
/// `interface Shape { fn area(s: Self) -> f64 ... }`. Members are signatures, with a body for a default.
#[derive(Clone, Debug)]
pub struct Iface {
    pub name: String,
    pub sp: Span,
    pub members: Vec<Member>,
    /// filled in by src/iface.rs: the enum that holds a value of the interface (none while nothing implements
    /// it), and the impls of it, in Prog::impls
    pub en: Option<usize>,
    pub impls: Vec<usize>,
}
#[derive(Clone, Debug)]
pub struct Member {
    /// the signature, and the default body if there is one; never in Prog::funcs
    pub f: Func,
    pub default: bool,
    /// src/iface.rs: the default as a generic function over Self (in Prog::gfuncs), and the function that
    /// dispatches on a value of the interface (in Prog::funcs) when one can
    pub generic: Option<usize>,
    pub dispatch: Option<usize>,
}
/// `impl Shape for Circle { ... }`: the interface as written, its span, the type, and the span of `impl`.
#[derive(Clone, Debug)]
pub struct Impl {
    pub iface: String,
    pub isp: Span,
    pub ty: TyEx,
    pub sp: Span,
    /// the functions written in it, moved to Prog::funcs by src/iface.rs, which also sets `of` (the interface)
    /// and `variant` (in the interface's enum)
    pub funcs: Vec<Func>,
    pub fns: Vec<usize>,
    pub of: Option<usize>,
    pub variant: usize,
}
/// Is this the name of an operator function, `fn +(a: Fixed, b: Fixed) -> Fixed`?
pub fn is_op_name(n: &str) -> bool {
    n.starts_with(|c: char| !c.is_ascii_alphanumeric() && c != '_')
}
/// Operator names a program can define, and those made from `==` and `<`.
pub const OPS: &[&str] = &["+", "-", "*", "/", "%", "&", "|", "^", "<<", ">>", "==", "<", "~", "[]", "[]="];
pub const MADE_OPS: &[&str] = &["!=", ">", "<=", ">="];
/// `@name` or `@name(a, b)` before a function, a parameter or a field. `on`: the span of that name.
#[derive(Clone, Debug)]
pub struct Attr {
    pub name: String,
    pub args: Vec<String>,
    pub sp: Span,
    pub on: Span,
}

/// Pointers of 4 bytes: set once, before the program is read, by builds for wasm32 (see src/wasm.rs).
static PTR32: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
pub fn set_ptr32() {
    PTR32.store(true, std::sync::atomic::Ordering::Relaxed);
}
pub fn ptr32() -> bool {
    PTR32.load(std::sync::atomic::Ordering::Relaxed)
}

impl Ty {
    /// An enum without any values, which is just a number.
    pub fn is_plain_enum(&self) -> bool {
        matches!(self, Ty::Enum(_, 1..))
    }
    /// Bytes in memory.
    pub fn size(&self) -> i64 {
        match self {
            Ty::Bool | Ty::I8 | Ty::U8 | Ty::Enum(_, 1) => 1,
            Ty::I16 | Ty::U16 | Ty::Enum(_, 2) => 2,
            Ty::Int | Ty::U32 | Ty::F32 | Ty::Enum(_, 4) => 4,
            Ty::I128 | Ty::U128 => 16,
            t if t.is_pointer() && ptr32() => 4,
            _ => 8,
        }
    }
    /// Held in memory as a pointer: texts, arrays, maps, structs, enums with values, functions, C pointers.
    pub fn is_pointer(&self) -> bool {
        matches!(self, Ty::Str | Ty::Ptr | Ty::Obj | Ty::Arr(_) | Ty::Map(..) | Ty::Struct(_) | Ty::Fn(..) | Ty::Enum(_, 0) | Ty::Handle(..))
    }
    /// A task, channel, mutex, atomic, atomics or ring: a region that keeps one owns a reference (tn_handle in runtime.c).
    pub fn counted(&self) -> bool {
        matches!(self, Ty::Handle(k, _) if !matches!(*k, GRAPH | SHARED_PTR))
    }
    /// How the runtime reads this in memory: the TN_ constants in runtime.c.
    pub fn kind(&self) -> i64 {
        match self {
            Ty::I8 => 0,
            Ty::U8 | Ty::Bool | Ty::Enum(_, 1) => 1,
            Ty::I16 => 2,
            Ty::U16 | Ty::Enum(_, 2) => 3,
            Ty::Int | Ty::Enum(_, 4) => 4,
            Ty::U32 => 5,
            Ty::U64 => 7,
            Ty::F32 => 8,
            Ty::Float => 9,
            Ty::Str => 10,
            Ty::I128 => 11,
            Ty::U128 => 12,
            t if t.is_pointer() && ptr32() => 4,
            _ => 6,
        }
    }
    /// The type of an expression that reads this.
    pub fn val(&self) -> Ty {
        match self {
            Ty::I8 | Ty::I16 | Ty::U8 | Ty::U16 => Ty::Int,
            Ty::U32 => Ty::Long,
            t => t.clone(),
        }
    }
    /// Only for stored data?
    pub fn small(&self) -> bool {
        matches!(self, Ty::I8 | Ty::I16 | Ty::U8 | Ty::U16 | Ty::U32)
    }
    /// An f64 or f32.
    pub fn is_float(&self) -> bool {
        matches!(self, Ty::Float | Ty::F32)
    }
    pub fn is_integer(&self) -> bool {
        matches!(self, Ty::Int | Ty::Long | Ty::U64 | Ty::I128 | Ty::U128)
    }
    /// An i128 or u128, which takes two registers and works in fewer places.
    pub fn is_128(&self) -> bool {
        matches!(self, Ty::I128 | Ty::U128)
    }
    pub fn unsigned(&self) -> bool {
        matches!(self, Ty::U64 | Ty::U128)
    }
    /// Does an expression of this type become a `to` by itself?
    pub fn widens(&self, to: &Ty) -> bool {
        matches!((self, to), (Ty::Int, Ty::Long) | (Ty::Int | Ty::Long | Ty::U64, Ty::I128) | (Ty::U64, Ty::U128))
    }
    /// Smallest and largest value, or ANY for u64, i128 and u128.
    pub fn rg(&self) -> Rg {
        match self {
            Ty::I8 => (-128, 127),
            Ty::U8 => (0, 255),
            Ty::I16 => (-32768, 32767),
            Ty::U16 => (0, 65535),
            Ty::Int => (i32::MIN as i64, i32::MAX as i64),
            Ty::U32 => (0, u32::MAX as i64),
            _ => ANY,
        }
    }
}

impl Prog {
    /// For a program that runs without its tests: what they do with a function, such as a callback that keeps what it gets,
    /// must not count in what the program may free.
    pub fn leave_tests(&mut self) {
        self.funcs.iter_mut().filter(|f| f.is_test).for_each(|f| f.body.clear());
    }
    /// Does the program delete values of this type somewhere (spec/delete.md)?
    pub fn deletes(&self, t: &Ty) -> bool {
        match t {
            Ty::Struct(i) => self.structs[*i].del,
            Ty::Arr(_) | Ty::Map(..) => self.deleted.contains(t),
            _ => false,
        }
    }
    /// The standard module that has this place, if any.
    pub fn std_at(&self, sp: Span) -> Option<&str> {
        self.std.iter().find(|m| m.1 <= sp.s && sp.s < m.2).map(|m| crate::stdlib::module_of(&m.0))
    }
    /// `postgres.Db`: one for all threads, also when a function value that uses it is copied.
    pub fn is_database(&self, s: &Struct) -> bool {
        s.name == "Db" && self.std_at(s.sp) == Some("postgres")
    }
    /// A type with a `ptr` whose C side is made for several threads, so a copy of it may go to another one.
    pub fn is_shared(&self, s: &Struct) -> bool {
        matches!((self.std_at(s.sp), s.name.as_str()), (Some("sqlite"), "Db" | "Rows"))
    }
    /// The enum of `t` when it is a value enum (spec/values.md).
    pub fn venum(&self, t: &Ty) -> Option<usize> {
        match t {
            Ty::Enum(i, 0) if self.enums[*i].value => Some(*i),
            _ => None,
        }
    }
    /// The bytes of a `t` in an array
    pub fn item_size(&self, t: &Ty) -> i64 {
        match (self.value(t), self.venum(t)) {
            (Some(s), _) => self.structs[s].vat.size,
            (_, Some(e)) => self.enums[e].vat.size,
            _ => t.size(),
        }
    }
    /// Is `t` kept as a value in compiled code: a value struct or a value enum?
    pub fn is_value(&self, t: &Ty) -> bool {
        self.value(t).is_some() || self.venum(t).is_some()
    }
    /// The struct of `t` when it is a value struct (spec/values.md).
    pub fn value(&self, t: &Ty) -> Option<usize> {
        match t {
            Ty::Struct(i) if self.structs[*i].value => Some(*i),
            _ => None,
        }
    }
    /// How the variable, array item, field or map value `e` is stored.
    pub fn place<'a>(&'a self, e: &'a Expr) -> &'a Ty {
        match &e.k {
            EK::Index(a, _) => match &a.ty {
                Ty::Arr(t) | Ty::Map(_, t) => t,
                _ => &e.ty,
            },
            EK::Field(x, _, _, i) => match &x.ty {
                Ty::Struct(s) => &self.structs[*s].tys[*i],
                _ => &e.ty,
            },
            _ => &e.ty,
        }
    }
}

/// The operand and the target type of a B::Wrap.
pub fn wrapped(e: &Expr) -> Option<(&Expr, Ty)> {
    match &e.k {
        EK::Call(_, _, a, Callee::Builtin(B::Wrap)) => Some((&a[0], wrap_to(&a[1]))),
        _ => None,
    }
}
/// The type that the second argument of a B::Wrap stands for: the inverse of `Ty::kind`
pub fn wrap_to(k: &Expr) -> Ty {
    let EK::Int(k) = k.k else { unreachable!() };
    [Ty::I8, Ty::U8, Ty::I16, Ty::U16, Ty::Int, Ty::U32, Ty::Long, Ty::U64, Ty::F32, Ty::Float, Ty::Str, Ty::I128, Ty::U128][k as usize].clone()
}

/// Is all of `a` in `b`?
pub fn within(a: Rg, b: Rg) -> bool {
    a.0 >= b.0 && a.1 <= b.1
}
/// Can `l op r` leave the range of int, so that it needs a check? Only an int is checked; others wrap.
pub fn overflows(op: Op, ty: &Ty, l: Rg, r: Rg) -> bool {
    *ty == Ty::Int && matches!(op, Op::Add | Op::Sub | Op::Mul) && {
        let (a, b) = exact(op, l, r);
        a < i32::MIN as i128 || b > i32::MAX as i128
    }
}
pub fn exact(op: Op, l: Rg, r: Rg) -> (i128, i128) {
    let (a, b, c, d) = (l.0 as i128, l.1 as i128, r.0 as i128, r.1 as i128);
    match op {
        Op::Add => (a + c, b + d),
        Op::Sub => (a - d, b - c),
        _ => {
            let p = [a * c, a * d, b * c, b * d];
            (*p.iter().min().unwrap(), *p.iter().max().unwrap())
        }
    }
}
/// The range of `l op r`, computed as a `ty`.
pub fn op_range(op: Op, ty: &Ty, l: Rg, r: Rg) -> Rg {
    let full = ty.rg();
    if !matches!(ty, Ty::Int | Ty::Long) {
        return full;
    }
    let big = |x: Rg| x.0.unsigned_abs().max(x.1.unsigned_abs()) as i128;
    let (a, b) = match op {
        Op::Add | Op::Sub | Op::Mul => exact(op, l, r),
        Op::BitAnd if l.0 >= 0 && r.0 >= 0 => (0, l.1.min(r.1) as i128),
        Op::BitAnd if l.0 >= 0 => (0, l.1 as i128),
        Op::BitAnd if r.0 >= 0 => (0, r.1 as i128),
        Op::BitOr | Op::BitXor if l.0 >= 0 && r.0 >= 0 => (0, (1i128 << (64 - l.1.max(r.1).leading_zeros())) - 1),
        Op::Shr if r.0 == r.1 && (0..32).contains(&r.0) => (l.0 as i128 >> r.0, l.1 as i128 >> r.0),
        Op::Shr => (l.0.min(0) as i128, l.1.max(0) as i128),
        Op::Shl if r.0 == r.1 && (0..32).contains(&r.0) => {
            let x = ((l.0 as i128) << r.0, (l.1 as i128) << r.0);
            return if x.0 >= full.0 as i128 && x.1 <= full.1 as i128 { (x.0 as i64, x.1 as i64) } else { full };
        }
        // a divisor whose range leaves out 0: the quotient is monotonic in both, so the corners bound it (`(lo+hi)/2`)
        Op::Div if r.0 > 0 || r.1 < 0 => {
            let q = [(l.0, r.0), (l.0, r.1), (l.1, r.0), (l.1, r.1)].map(|(x, y)| x as i128 / y as i128);
            (*q.iter().min().unwrap(), *q.iter().max().unwrap())
        }
        Op::Div if l.0 >= 0 && r.0 >= 0 => (0, l.1 as i128),
        Op::Div => (-big(l), big(l)),
        Op::Rem => {
            let m = (big(r) - 1).max(0);
            ((l.0 as i128).clamp(-m, 0), (l.1 as i128).clamp(0, m))
        }
        _ => return full,
    };
    if *ty == Ty::Long && (a < full.0 as i128 || b > full.1 as i128) {
        return full; // it wraps
    }
    // what would leave the range of an int has stopped the program
    (a.clamp(full.0 as i128, full.1 as i128) as i64, b.clamp(full.0 as i128, full.1 as i128) as i64)
}

impl B {
    /// A whitelist: a new built-in counts as harmful until it is added here.
    pub fn computes(self) -> bool {
        matches!(
            self,
            B::Str | B::Len | B::Array | B::Int | B::Long | B::U64 | B::I128 | B::U128 | B::Float | B::Sqrt | B::Floor | B::Slice | B::Chr
                | B::Abs | B::Min | B::Max | B::Split | B::Join | B::Find | B::Has | B::Get | B::Keys
                | B::Filter | B::Map | B::Any | B::All | B::Count | B::Sum | B::Range | B::Unique | B::Contains
                | B::Replace | B::Trim | B::Upper | B::Lower | B::StartsWith | B::EndsWith | B::Copy | B::Hash
                | B::Args | B::ReadInput | B::ReadFile | B::FileExists | B::IsInt | B::IsLong | B::IsFloat | B::Wrap | B::Checked
        )
    }
}
impl Expr {
    /// True when evaluating this cannot call user code or change the size of an array or map.
    pub fn is_simple(&self) -> bool {
        self.simple(&|_| false)
    }
    /// The same, but functions that only compute count as harmless too.
    pub fn is_quiet(&self, p: &Prog) -> bool {
        self.simple(&|f| !p.funcs[f].changes())
    }
    /// `calls`: is a call of this function harmless?
    pub fn simple(&self, calls: &dyn Fn(usize) -> bool) -> bool {
        match &self.k {
            EK::Int(_) | EK::Huge(_) | EK::Float(_) | EK::Bool(_) | EK::Str(_) | EK::Var(..) => true,
            EK::Bin(_, l, r) | EK::Index(l, r) => l.simple(calls) && r.simple(calls),
            EK::Neg(x) | EK::Not(x) | EK::Inv(x) | EK::Widen(x) | EK::Field(x, ..) => x.simple(calls),
            EK::Array(_) | EK::Struct(..) | EK::Map(_) | EK::Func(_) | EK::Match(_) | EK::Known | EK::Generic(..) => false,
            EK::Closure(..) | EK::CallFn(..) | EK::Fmt(_) => false,
            EK::Cap(x, _) => x.simple(calls),
            EK::Variant(_, _, a) => a.iter().all(|x| x.simple(calls)),
            EK::Fun(_, body) => body.simple(calls),
            EK::Call(_, _, a, Callee::Builtin(b)) => b.computes() && a.iter().all(|x| x.simple(calls)),
            EK::Call(_, _, a, Callee::User(f)) => calls(*f) && a.iter().all(|x| x.simple(calls)),
            EK::Call(..) => false,
        }
    }
}

/// The name of a struct as the program has it, without what the compiler adds: `2_` in front for file 2 and
/// `__5` behind for an instance of a generic.
pub fn own_name(n: &str) -> &str {
    let n = n.split_once('_').filter(|x| !x.0.is_empty() && x.0.bytes().all(|c| c.is_ascii_digit())).map_or(n, |x| x.1);
    n.rsplit_once("__").filter(|x| !x.0.is_empty() && !x.1.is_empty() && x.1.bytes().all(|c| c.is_ascii_digit())).map_or(n, |x| x.0)
}
