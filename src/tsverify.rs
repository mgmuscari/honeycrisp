//! The bytecode verifier's host reference (Threadsnake T7b U10a, mailbox
//! #49, #51, #53): the rules a code object must keep for the VM to run it
//! without a check of its own, over a code object read out of the
//! emulator's memory. The ROM's verifier (rom/threadsnake, U10a) keeps the
//! same rules; the two must agree on every code object (a test oracle, as
//! src/prodos.rs is for the ROM's ProDOS).
//!
//! The abstract state at each instruction: a kind per stack cell (the
//! reviewer's lattice, #42.1, #52.3) and per local slot (a value, a cell,
//! or a parameter its callers fix: an iterator, a namespace), the join of
//! every edge into it, to a fixpoint. A cache replaces the compiler (#52),
//! so every invariant the compiler keeps is a rule here, wherever the code
//! that relies on it lives.

use std::collections::{BTreeMap, BTreeSet};

pub const TY_STR: u8 = 1;
pub const TY_CODE: u8 = 2;
pub const TY_TUPLE: u8 = 9;

pub const CO_VERSION: usize = 4;
pub const CO_NARGS: usize = 5;
pub const CO_NLOCALS: usize = 6;
pub const CO_STACK: usize = 7;
pub const CO_NAME: usize = 8;
pub const CO_NCONSTS: usize = 12;
pub const CO_BC: usize = 14;
pub const CO_KWONLY: usize = 16;
pub const CO_FLAGS: usize = 17;
pub const CO_NCELL: usize = 18;
pub const CO_NFREE: usize = 19;
pub const CO_NQUAL: usize = 20;
pub const CO_POSONLY: usize = 21;
pub const CO_BCLEN: usize = 22;
pub const CO_LINES: usize = 24;
pub const CO_EXTAB: usize = 26;
pub const CO_GSL: usize = 28;
pub const CO_CONSTS: usize = 36;
pub const GS_SIZE: usize = 12;

pub const CF_VARARGS: u8 = 1;
pub const CF_VARKW: u8 = 2;
pub const CF_GEN: u8 = 4;
pub const CF_DRIVER: u8 = 8;

pub const C_NONE: u32 = 4;
pub const C_FALSE: u32 = 8;
pub const C_TRUE: u32 = 12;

/// The opcodes (defs.s OP_*), by number.
pub mod op {
    pub const LOAD_CONST: u8 = 0;
    pub const LOAD_GLOBAL: u8 = 1;
    pub const STORE_GLOBAL: u8 = 2;
    pub const LOAD_FAST: u8 = 3;
    pub const STORE_FAST: u8 = 4;
    pub const POP_TOP: u8 = 5;
    pub const DUP_TOP: u8 = 6;
    pub const ROT_TWO: u8 = 7;
    pub const ROT_THREE: u8 = 8;
    pub const BINARY: u8 = 9;
    pub const NEG: u8 = 10;
    pub const POS: u8 = 11;
    pub const NOT: u8 = 12;
    pub const JUMP: u8 = 13;
    pub const POP_JUMP_IF_FALSE: u8 = 14;
    pub const JUMP_IF_FALSE_OR_POP: u8 = 15;
    pub const JUMP_IF_TRUE_OR_POP: u8 = 16;
    pub const CALL: u8 = 17;
    pub const RETURN: u8 = 18;
    pub const PRINT_EXPR: u8 = 19;
    pub const MAKE_FUNCTION: u8 = 20;
    pub const GET_ITER: u8 = 21;
    pub const FOR_ITER: u8 = 22;
    pub const BUILD_LIST: u8 = 23;
    pub const BUILD_TUPLE: u8 = 24;
    pub const SUBSCR: u8 = 25;
    pub const STORE_SUBSCR: u8 = 26;
    pub const DELETE_GLOBAL: u8 = 27;
    pub const DELETE_SUBSCR: u8 = 28;
    pub const DELETE_FAST: u8 = 29;
    pub const UNPACK_SEQUENCE: u8 = 30;
    pub const DUP_TOP_TWO: u8 = 31;
    pub const BUILD_SLICE: u8 = 32;
    pub const UNPACK_EX: u8 = 33;
    pub const BUILD_MAP: u8 = 34;
    pub const BUILD_SET: u8 = 35;
    pub const LIST_APPEND: u8 = 36;
    pub const SET_ADD: u8 = 37;
    pub const MAP_ADD: u8 = 38;
    pub const LOAD_ATTR: u8 = 39;
    pub const LOAD_METHOD: u8 = 40;
    pub const CALL_KW: u8 = 41;
    pub const CALL_METHOD: u8 = 42;
    pub const CALL_METHOD_KW: u8 = 43;
    pub const STORE_ATTR: u8 = 44;
    pub const DELETE_ATTR: u8 = 45;
    pub const INVERT: u8 = 46;
    pub const LIST_TO_TUPLE: u8 = 47;
    pub const SET_CONSTS: u8 = 48;
    pub const CALL_EX: u8 = 49;
    pub const STAR_EXTEND: u8 = 50;
    pub const DICT_MERGE: u8 = 51;
    pub const LOAD_DEREF: u8 = 52;
    pub const STORE_DEREF: u8 = 53;
    pub const DELETE_DEREF: u8 = 54;
    pub const MAKE_CELLS: u8 = 55;
    pub const PYDONE: u8 = 56;
    pub const YIELD_VALUE: u8 = 57;
    pub const GENRET: u8 = 58;
    pub const SEND: u8 = 59;
    pub const RAISE: u8 = 60;
    pub const RERAISE: u8 = 61;
    pub const PUSH_EXC: u8 = 62;
    pub const POP_EXCEPT: u8 = 63;
    pub const EXC_MATCH: u8 = 64;
    pub const FINALLY: u8 = 65;
    pub const END_FINALLY: u8 = 66;
    pub const POP_FINALLY: u8 = 67;
    pub const FRAME_IN: u8 = 68;
    pub const FRAME_OUT: u8 = 69;
    pub const LOAD_NAME: u8 = 70;
    pub const STORE_NAME: u8 = 71;
    pub const DELETE_NAME: u8 = 72;
    pub const LOAD_CLASSDEREF: u8 = 73;
    pub const BEFORE_WITH: u8 = 74;
    pub const WITH_EXIT: u8 = 75;
    pub const NOP: u8 = 76;
    pub const CONVERT: u8 = 77;
    pub const FORMAT: u8 = 78;
    pub const BUILD_STRING: u8 = 79;
    pub const JUMP_BACKWARD: u8 = 80;
    pub const COUNT: u8 = 81;
}

pub const B_OR: u8 = 20;
pub const B_INPLACE: u8 = 32;
pub const MF_DEFAULTS: u16 = 0x4000;
pub const MF_KWDEFAULTS: u16 = 0x2000;
pub const MF_INDEX: u16 = 0x0FFF;
pub const CX_DICT: u8 = 1;
pub const CX_METHOD: u8 = 2;
pub const CX_PAIR: u8 = 4;
pub const FW_NORMAL: u8 = 0;
pub const FW_EXC: u8 = 1;
pub const FW_RETURN: u8 = 2;
pub const FW_JUMP: u8 = 3;
/// FINALLYs with a stub one code object may have (verify.s TV_NSTUB)
pub const STUB_SITES: usize = 23;
/// The cells past CO_STACK's own the VM spends itself (defs.s CO_SPARE:
/// cl_call, dn_attrcall, gen_opcall, FORMAT's '' spec, dn_redirect), so
/// code may reach CO_STACK - CO_SPARE, no further (reviewer #69.1, #70)
pub const CO_SPARE: usize = 2;

/// How far above its depth before an opcode reaches inside itself, past
/// both ends (#69.1): BEFORE_WITH's [exit m enter m] for enter's call, and
/// WITH_EXIT's [exit m a b c] for exit's. Every other op's highest point
/// is where it starts or ends.
pub fn peak(o: u8) -> usize {
    match o {
        op::BEFORE_WITH => 3,
        op::WITH_EXIT => 5,
        _ => 0,
    }
}


pub const C_NOTIMPL: u32 = 0x10;
pub const C_BUILTIN: u32 = 0x40;
pub const C_EXC: u32 = 0x0A00;
pub const BI_N: u32 = 102;
pub const EX_N: u32 = 31;
pub const GS_EPOCH: usize = 0;
pub const GS_NAME: usize = 6;
/// comprehensions.s: the name of a comprehension's iterator parameter
pub const NAME_DOT0: u16 = 0xFFFE;

/// A stack cell's kind (#51, #53): the reviewer's lattice. Ordinary
/// objects join to Val; protocol kinds join only with themselves (a
/// record's W: the union of its stubs).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum K {
    Val,
    List,
    Set,
    Dict,
    Str,
    /// a tuple of this many name cells (a constant): CALL_KW's names
    KwNames(u16),
    /// a tuple, its length when known (BUILD_TUPLE n, a constant)
    Tuple(Option<u16>),
    Iter,
    Exc,
    /// the exception state PUSH_EXC saved (None or an exception)
    Prev,
    /// FINALLY's record [Prev' X W]: its prev, its X, its W
    RecPrev,
    RecX,
    RecW(W),
    /// LOAD_METHOD's second cell: a raw 0 or self
    Meth0,
    /// LOAD_METHOD's first cell
    Meth,
    /// a raw 0 (a constant): a keyword-only parameter with no default
    Zero,
    /// BUILD_TUPLE over raw 0s: MAKE_FUNCTION's keyword-only defaults only
    KwDef(u16),
    /// a function MAKE_FUNCTION made of code constant k, not yet escaped:
    /// how it's called decides its parameters' kinds (#52)
    Fn(u16),
}

/// A record's W: what END_FINALLY may do with it.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Default)]
pub struct W {
    /// False (on) or True (re-raise X, an exception) may be in it
    pub plain: bool,
    /// the stubs it may name
    pub stubs: Vec<u16>,
}

impl K {
    /// An ordinary object: anything a generic consumer may take. A Fn is
    /// one, but taking it as a value lets it escape.
    ///
    /// Prev is a protocol kind too: RecPrev joins up to it, so if Prev
    /// were an object a check could fail on an early state of a cell and
    /// pass on its final one. Every check's passing kinds are then closed
    /// downward, every join is a lattice's, and the verdict is the same in
    /// any order of the worklist (the ROM's is not this one's).
    pub fn object(&self) -> bool {
        !matches!(self, K::Prev | K::RecPrev | K::RecX | K::RecW(_) | K::Meth0 | K::Zero | K::KwDef(_))
    }

    /// The join of two kinds, or None when they can't meet; a Fn lost in
    /// the join escapes (its constant index into `esc`).
    pub fn join(&self, o: &K, esc: &mut BTreeSet<u16>) -> Option<K> {
        if self == o {
            return Some(self.clone());
        }
        for k in [self, o] {
            if let K::Fn(i) = k {
                esc.insert(*i);
            }
        }
        match (self, o) {
            (K::RecW(a), K::RecW(b)) => {
                let mut st = a.stubs.clone();
                for x in &b.stubs {
                    if !st.contains(x) {
                        st.push(*x)
                    }
                }
                st.sort();
                Some(K::RecW(W { plain: a.plain || b.plain, stubs: st }))
            }
            (K::Tuple(_) | K::KwNames(_), K::Tuple(_) | K::KwNames(_)) => Some(K::Tuple(None)),
            // (all three hold None or an exception: vm_exc's, as
            // POP_EXCEPT takes them; a record's prev that has joined a
            // handler's is no longer a record's)
            (K::Exc | K::Prev | K::RecPrev, K::Exc | K::Prev | K::RecPrev) => Some(K::Prev),
            (a, b) if a.object() && b.object() => Some(K::Val),
            _ => None,
        }
    }

    fn tuple_len(&self) -> Option<u16> {
        match self {
            K::Tuple(n) => *n,
            K::KwNames(n) => Some(*n),
            _ => None,
        }
    }
}

/// A local slot's kind: a value (or unbound), a cell, or (a parameter the
/// callers fix, #52) an iterator or a namespace dict.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum L {
    Val,
    Cell,
    Iter,
    Dict,
}

impl L {
    fn join(self, o: L) -> L {
        if self == o { self } else { L::Val }
    }
}

/// The abstract state at an instruction.
#[derive(Clone, Debug, PartialEq)]
pub struct St {
    pub s: Vec<K>,
    pub l: Vec<L>,
}

/// A constant, as the verifier sees it.
#[derive(Clone, Debug, PartialEq)]
pub enum Const {
    Int,
    Imm(u32),
    Str,
    /// a tuple of n items: all name cells (CALL_KW's names), or all small
    /// ints (MAKE_CELLS's slots, their values)
    Tuple { n: u16, names: bool, ints: Option<Vec<u32>> },
    /// a code object constant (its address)
    Code(u32),
    Other(u8),
}

/// One code object, read out of memory.
#[derive(Clone, Debug)]
pub struct Code {
    pub addr: u32,
    pub raw: Vec<u8>,
    pub consts: Vec<Const>,
}

/// Memory, as the emulator's bus.
pub trait Mem {
    fn rd(&mut self, a: u32) -> u8;
    fn rd16(&mut self, a: u32) -> u16 {
        self.rd(a) as u16 | (self.rd(a + 1) as u16) << 8
    }
    fn rd32(&mut self, a: u32) -> u32 {
        self.rd16(a) as u32 | (self.rd16(a + 2) as u32) << 16
    }
}

impl<F: FnMut(u32) -> u8> Mem for F {
    fn rd(&mut self, a: u32) -> u8 {
        self(a)
    }
}

/// A cell that names a heap object: its address.
fn ptr(c: u32) -> Option<u32> {
    (c & 3 == 0 && c >> 16 >= 7).then_some(c)
}

/// A name cell (4n + 2): its name.
fn name_cell(c: u32) -> Option<u32> {
    (c & 3 == 2 && c >> 16 == 0).then_some(c >> 2)
}

fn read_const<M: Mem>(m: &mut M, c: u32, nm_count: u32) -> Const {
    if c & 1 == 1 {
        return Const::Int;
    }
    let Some(p) = ptr(c) else { return Const::Imm(c) };
    match m.rd(p) {
        TY_STR => Const::Str,
        TY_CODE => Const::Code(p),
        TY_TUPLE => {
            let n = m.rd16(p + 4);
            let mut names = true;
            let mut ints = Some(Vec::new());
            for i in 0..n as u32 {
                let e = m.rd32(p + 8 + 4 * i);
                names &= name_cell(e).is_some_and(|x| x < nm_count);
                if e & 1 == 1 {
                    if let Some(v) = &mut ints {
                        v.push(e >> 1)
                    }
                } else {
                    ints = None
                }
            }
            Const::Tuple { n, names, ints }
        }
        t => Const::Other(t),
    }
}

impl Code {
    pub fn read<M: Mem>(m: &mut M, addr: u32, nm_count: u32) -> Code {
        let size = m.rd16(addr + 2) as usize;
        let raw: Vec<u8> = (0..size as u32).map(|i| m.rd(addr + i)).collect();
        // (an object too small for a header has no constants: header()
        // rejects it)
        let n = if size < CO_CONSTS { 0 } else { u16::from_le_bytes([raw[CO_NCONSTS], raw[CO_NCONSTS + 1]]) as usize };
        let consts = (0..n)
            .map(|i| {
                let o = CO_CONSTS + 4 * i;
                if o + 4 > raw.len() {
                    return Const::Other(0xFF);
                }
                read_const(m, u32::from_le_bytes([raw[o], raw[o + 1], raw[o + 2], raw[o + 3]]), nm_count)
            })
            .collect();
        Code { addr, raw, consts }
    }

    fn u8(&self, o: usize) -> u8 { self.raw.get(o).copied().unwrap_or(0) }
    fn u16(&self, o: usize) -> u16 { self.u8(o) as u16 | (self.u8(o + 1) as u16) << 8 }
    pub fn nargs(&self) -> usize { self.u8(CO_NARGS) as usize }
    pub fn nlocals(&self) -> usize { self.u8(CO_NLOCALS) as usize }
    pub fn stack(&self) -> usize { self.u8(CO_STACK) as usize }
    pub fn flags(&self) -> u8 { self.u8(CO_FLAGS) }
    pub fn kwonly(&self) -> usize { self.u8(CO_KWONLY) as usize }
    pub fn ncell(&self) -> usize { self.u8(CO_NCELL) as usize }
    pub fn nfree(&self) -> usize { self.u8(CO_NFREE) as usize }
    pub fn nqual(&self) -> usize { self.u8(CO_NQUAL) as usize }
    pub fn posonly(&self) -> usize { self.u8(CO_POSONLY) as usize }
    pub fn bc(&self) -> usize { self.u16(CO_BC) as usize }
    pub fn bclen(&self) -> usize { self.u16(CO_BCLEN) as usize }
    fn names_at(&self) -> usize { CO_CONSTS + 4 * self.consts.len() }
    fn free_at(&self) -> usize { self.names_at() + 2 * self.nlocals() + 2 * self.nqual() }
    fn cells_at(&self) -> usize { self.free_at() + 4 * self.nfree() }
    /// Free variable i: (its name, the enclosing frame's slot).
    pub fn free(&self, i: usize) -> (u16, u16) {
        let o = self.free_at() + 4 * i;
        (self.u16(o), self.u16(o + 2))
    }
    /// Cell i's local slot.
    pub fn cell(&self, i: usize) -> u16 { self.u16(self.cells_at() + 2 * i) }
    pub fn op(&self, pc: usize) -> u8 { self.u8(self.bc() + pc) }
    pub fn a8(&self, pc: usize) -> u8 { self.u8(self.bc() + pc + 1) }
    pub fn a16(&self, pc: usize) -> u16 { self.u16(self.bc() + pc + 1) }
    /// The exception table: (start, end, handler, depth, kind, parent).
    pub fn extab(&self) -> Vec<(u16, u16, u16, u8, u8, u16)> {
        let at = self.u16(CO_EXTAB) as usize;
        let n = self.u16(at) as usize;
        (0..n)
            .map(|i| {
                let o = at + 2 + 10 * i;
                let dk = self.u16(o + 6);
                (self.u16(o), self.u16(o + 2), self.u16(o + 4), dk as u8, (dk >> 8) as u8, self.u16(o + 8))
            })
            .collect()
    }
    /// The entry state's locals: the cell table's slots are cells, the
    /// frees after the locals cells (or a raw 0: a free the compiler left
    /// as a global, $FFFF), parameters as the callers fix them.
    fn entry(&self, params: Option<&[L]>, frees: Option<&[L]>) -> Vec<L> {
        let nl = self.nlocals();
        let mut l = vec![L::Val; nl + self.nfree()];
        if let Some(p) = params {
            for (i, k) in p.iter().enumerate().take(nl) {
                l[i] = *k;
            }
        }
        for i in 0..self.ncell() {
            let s = self.cell(i) as usize;
            if s < nl {
                l[s] = L::Cell;
            }
        }
        for i in 0..self.nfree() {
            l[nl + i] = match frees {
                Some(f) => f.get(i).copied().unwrap_or(L::Val),
                None if self.free(i).1 != 0xFFFF => L::Cell,
                None => L::Val,
            };
        }
        l
    }
}

/// The opcodes' lengths (closures.s op_len, read out of the ROM image).
pub type OpLen = [u8; op::COUNT as usize];

/// What a rule found wrong, and where.
#[derive(Debug, Clone, PartialEq)]
pub struct Reject {
    pub code: u32,
    pub pc: usize,
    pub why: String,
}

/// How a code object is entered (#51, #52).
#[derive(Clone, Debug, PartialEq)]
pub enum Entry {
    /// a module's (or an exec's) code: no parameters, no frees
    Module,
    /// MAKE_FUNCTION's: its parameters as every call passes them (None:
    /// it escaped, any value); its frees as the frames that made it had
    /// them (a cell, or not: a free the compiler left as a global, a raw
    /// 0, never dereferenced). None: a cell for each with a slot.
    Function(Option<Vec<L>>, Option<Vec<L>>),
}

/// The per-pc record the live compare checks (#42.2): the kinds on the
/// stack at each instruction reached.
pub type States = BTreeMap<usize, Vec<K>>;

/// The instructions that never raise where they are: no exception edge
/// from them. Every other one may (a Ctrl-C at every call, MemoryError at
/// every allocation, a frame's error at every call). A jump's Ctrl-C is
/// raised where it lands (op_jump polls after the jump).
fn raises(o: u8) -> bool {
    !matches!(
        o,
        op::LOAD_CONST
            | op::JUMP
            | op::JUMP_BACKWARD
            // (it leaves the frame first: what a dunder's return raises
            // is the caller's)
            | op::RETURN
            | op::STORE_FAST
            | op::POP_TOP
            | op::DUP_TOP
            | op::DUP_TOP_TWO
            | op::ROT_TWO
            | op::ROT_THREE
            | op::NOP
            | op::PUSH_EXC
            | op::POP_EXCEPT
            | op::FINALLY
            | op::POP_FINALLY
    )
}

/// What the calls of a MAKE_FUNCTION'd code constant pass it.
#[derive(Clone, Debug, Default)]
struct Calls {
    /// the argument count, and each argument's kind, joined over every call
    seen: Option<(usize, Vec<L>)>,
}

pub struct Verifier<'a, M: Mem> {
    pub mem: &'a mut M,
    pub op_len: OpLen,
    /// the names table's size (nm_count): every name operand under it
    pub nm_count: u32,
    /// builtins a program can't spell (bi_names's `<...>`), by number,
    /// that the compiler's code still loads as constants: the allow-list
    pub hidden: Vec<bool>,
    pub hidden_ok: Vec<u32>,
    /// a cache's code objects (U10b): every global site unfilled
    pub fresh: bool,
    pub depth_limit: usize,
    pub states: BTreeMap<u32, States>,
    /// per code object, the highest the stack goes (a peak's included):
    /// the corpus checks it equals the compiler's own count, CO_STACK -
    /// CO_SPARE (#69.1)
    pub highest: BTreeMap<u32, usize>,
}

/// The hidden builtins the compiler's code loads (cp_hidden, #53):
/// <mkclass> (a class statement), <imp> and <impstar> (import).
pub const HIDDEN_OK: [u32; 3] = [53, 89, 90];

impl<'a, M: Mem> Verifier<'a, M> {
    pub fn new(mem: &'a mut M, op_len: OpLen, nm_count: u32, hidden: Vec<bool>) -> Self {
        Verifier {
            mem,
            op_len,
            nm_count,
            hidden,
            hidden_ok: HIDDEN_OK.to_vec(),
            fresh: false,
            // (the compiler's own bound: defs.s LN_UNITS, the module and
            // 52 nested units)
            depth_limit: 52,
            states: BTreeMap::new(),
            highest: BTreeMap::new(),
        }
    }

    /// A module's code (as import and exec enter it).
    pub fn module(&mut self, addr: u32) -> Result<(), Reject> {
        self.code(addr, Entry::Module, 0)
    }

    /// A code object found without its parent (the corpus harness walks
    /// the heap): a module's if its header is one's, else a function
    /// called with anything.
    pub fn check(&mut self, addr: u32) -> Result<(), Reject> {
        let c = Code::read(self.mem, addr, self.nm_count);
        if module_kind(&c) {
            return self.code(addr, Entry::Module, 0);
        }
        // (a class body without its class statement, a failed compile's
        // leftover: entered as <mkclass>'s pattern enters one)
        let mut pc = 0;
        while pc < c.bclen() {
            let o = c.op(pc);
            if matches!(o, op::LOAD_NAME | op::STORE_NAME | op::DELETE_NAME | op::LOAD_CLASSDEREF) {
                return self.code(addr, Entry::Function(Some(vec![L::Dict]), None), 0);
            }
            pc += self.op_len.get(o as usize).copied().unwrap_or(1).max(1) as usize;
        }
        self.code(addr, Entry::Function(None, None), 0)
    }

    fn code(&mut self, addr: u32, entry: Entry, nest: usize) -> Result<(), Reject> {
        let c = Code::read(self.mem, addr, self.nm_count);
        let rj = |pc: usize, why: String| Reject { code: addr, pc, why };
        if nest > self.depth_limit {
            return Err(rj(0, "nested code objects past the depth bound".into()));
        }
        self.header(&c).map_err(|w| rj(0, w))?;
        let (params, frees) = match &entry {
            Entry::Module => {
                if !module_kind(&c) {
                    return Err(rj(0, "a module's code with parameters, frees or a yield".into()));
                }
                (None, None)
            }
            Entry::Function(p, f) => (p.clone(), f.clone()),
        };
        let l0 = c.entry(params.as_deref(), frees.as_deref());
        let mut out = Flow::default();
        self.flow(&c, l0, &mut out)?;
        self.states.insert(addr, out.states.iter().map(|(k, v)| (*k, v.s.clone())).collect());
        self.highest.insert(addr, out.highest);
        // Nested code objects: as this code made them (each MAKE_FUNCTION:
        // the frees it closes over cells there), else as exec runs them.
        // (each one's frees: a cell where every frame that made it had one)
        let mut made: BTreeMap<u16, Vec<L>> = BTreeMap::new();
        for (pc, k) in &out.makes {
            let Const::Code(p) = c.consts[*k as usize] else { unreachable!() };
            let child = Code::read(self.mem, p, self.nm_count);
            let here = &out.states[pc].l;
            let mut fl = Vec::new();
            for i in 0..child.nfree() {
                let (_, slot) = child.free(i);
                if slot != 0xFFFF && slot as usize >= here.len() {
                    return Err(rj(*pc, format!("free variable {i}'s outer slot {slot} past the frame")));
                }
                fl.push(if slot != 0xFFFF && here[slot as usize] == L::Cell { L::Cell } else { L::Val });
            }
            let e = made.entry(*k).or_insert_with(|| fl.clone());
            *e = e.iter().zip(&fl).map(|(a, b)| a.join(*b)).collect();
        }
        for (k, cn) in c.consts.iter().enumerate() {
            let Const::Code(p) = cn else { continue };
            let k = k as u16;
            // (a code constant nothing makes or loads is dead: the
            // compiler leaves one when it compiles an argument list twice)
            if !made.contains_key(&k) && !out.loaded.contains(&k) {
                continue;
            }
            let e = if let Some(fl) = made.get(&k) {
                let ps = if out.esc.contains(&k) {
                    None
                } else {
                    match out.calls.get(&k).and_then(|x| x.seen.clone()) {
                        Some((n, ls)) if n == c_nargs(self.mem, *p, self.nm_count) => Some(ls),
                        // (never called, or called short: its defaults fill the rest)
                        _ => None,
                    }
                };
                Entry::Function(ps, Some(fl.clone()))
            } else {
                Entry::Module
            };
            self.code(*p, e, nest + 1)?;
        }
        Ok(())
    }

    fn header(&self, c: &Code) -> Result<(), String> {
        let size = c.raw.len();
        if c.raw.first() != Some(&TY_CODE) || size < CO_CONSTS {
            return Err("not a code object".into());
        }
        let nl = c.nlocals();
        let params = c.nargs() + c.kwonly() + (c.flags() & CF_VARARGS != 0) as usize + (c.flags() & CF_VARKW != 0) as usize;
        if params > nl {
            return Err(format!("{params} parameters, {nl} locals"));
        }
        if c.posonly() > c.nargs() {
            return Err("posonly past nargs".into());
        }
        if c.ncell() > nl {
            return Err("more cells than locals".into());
        }
        if c.flags() & CF_DRIVER != 0 {
            return Err("Pythia's driver's code".into());
        }
        let tables_end = c.cells_at() + 2 * c.ncell();
        let bc = c.bc();
        let bce = bc + c.bclen();
        if bc < tables_end || bce > size {
            return Err(format!("bytecode at {bc}..{bce} outside {tables_end}..{size}"));
        }
        let lines = c.u16(CO_LINES) as usize;
        let extab = c.u16(CO_EXTAB) as usize;
        let gsl = c.u16(CO_GSL) as usize;
        if !(bce <= lines && lines <= extab && extab <= gsl && gsl <= size) {
            return Err(format!("tables out of order: bc end {bce}, lines {lines}, extab {extab}, gsl {gsl}, size {size}"));
        }
        // the line table: entries, first line, then (step u8, line s8)
        let ln = c.u16(lines) as usize;
        if lines + 4 + 2 * ln > extab {
            return Err("the line table runs past its end".into());
        }
        let mut at = 0usize;
        for i in 0..ln {
            at += c.u8(lines + 4 + 2 * i) as usize;
            if at > c.bclen() {
                return Err("a line entry past the bytecode".into());
            }
        }
        let xn = c.u16(extab) as usize;
        if extab + 2 + 10 * xn > gsl {
            return Err("the exception table runs past its end".into());
        }
        // (the sites: every whole GS_SIZE from CO_GSL, as modules.s's
        // epoch walk takes them; the rest padding)
        for at in (gsl..size.saturating_sub(GS_SIZE - 1)).step_by(GS_SIZE) {
            if c.u16(at + GS_NAME) as u32 >= self.nm_count {
                return Err(format!("global site {at}'s name"));
            }
            if self.fresh && c.u16(at + GS_EPOCH) != 0 {
                return Err(format!("global site {at} filled"));
            }
        }
        // names: the code's, its locals', its qualname's, its frees'
        let nm = |v: u16, mask: u16| ((v & mask) as u32) < self.nm_count;
        let cn = u32::from_le_bytes([c.u8(CO_NAME), c.u8(CO_NAME + 1), c.u8(CO_NAME + 2), c.u8(CO_NAME + 3)]);
        if cn != 0 && !name_cell(cn).is_some_and(|x| x < self.nm_count) {
            return Err("the code's name".into());
        }
        for i in 0..nl + c.nqual() {
            let n = c.u16(c.names_at() + 2 * i);
            // ($FFFE: a comprehension's iterator, .0, a parameter no name
            // finds: it's never unbound, so its name is never printed)
            if n == NAME_DOT0 && i < c.nargs() {
                continue;
            }
            if !nm(n, 0x7FFF) {
                return Err(format!("local or qualname name {i}: {:#x} of {}", c.u16(c.names_at() + 2 * i), self.nm_count));
            }
        }
        for i in 0..c.nfree() {
            let (n, slot) = c.free(i);
            if !nm(n, 0x3FFF) {
                return Err(format!("free variable {i}'s name"));
            }
            let _ = slot;
        }
        for (i, k) in c.consts.iter().enumerate() {
            match k {
                Const::Other(t) => return Err(format!("constant {i} of type {t}")),
                Const::Imm(v) => {
                    let v = *v;
                    let ok = matches!(v, 0 | C_NONE | C_FALSE | C_TRUE | C_NOTIMPL)
                        || (C_EXC..C_EXC + 4 * EX_N).contains(&v) && v % 4 == 0
                        || (C_BUILTIN..C_BUILTIN + 4 * BI_N).contains(&v) && v % 4 == 0 && {
                            let b = (v - C_BUILTIN) / 4;
                            !self.hidden.get(b as usize).copied().unwrap_or(true) || self.hidden_ok.contains(&b)
                        };
                    if !ok {
                        return Err(format!("constant {i}: immediate {v:#x}"));
                    }
                }
                _ => {}
            }
        }
        Ok(())
    }
}

fn module_kind(c: &Code) -> bool {
    c.nargs() == 0 && c.kwonly() == 0 && c.nfree() == 0 && c.flags() & (CF_GEN | CF_VARARGS | CF_VARKW) == 0
}

fn c_nargs<M: Mem>(m: &mut M, p: u32, _nm: u32) -> usize {
    m.rd(p + CO_NARGS as u32) as usize
}

/// What a code object's flow found.
#[derive(Default)]
struct Flow {
    states: BTreeMap<usize, St>,
    /// each MAKE_FUNCTION reached: (its pc, its code constant)
    makes: BTreeSet<(usize, u16)>,
    /// the code constants LOAD_CONST pushes (exec's, <mkclass>'s)
    loaded: BTreeSet<u16>,
    calls: BTreeMap<u16, Calls>,
    esc: BTreeSet<u16>,
    highest: usize,
}

fn join_st(a: &St, b: &St, esc: &mut BTreeSet<u16>) -> Result<St, String> {
    if a.s.len() != b.s.len() {
        return Err(format!("a join of depths {} and {}: {:?} and {:?}", a.s.len(), b.s.len(), a.s, b.s));
    }
    let mut s = Vec::with_capacity(a.s.len());
    for (x, y) in a.s.iter().zip(&b.s) {
        match x.join(y, esc) {
            Some(k) => s.push(k),
            None => return Err(format!("a join of {x:?} and {y:?}: {:?} and {:?}", a.s, b.s)),
        }
    }
    let l = a.l.iter().zip(&b.l).map(|(x, y)| x.join(*y)).collect();
    Ok(St { s, l })
}

impl<'a, M: Mem> Verifier<'a, M> {
    /// The control flow and the kinds: a fixpoint over the instructions,
    /// each state the join of every edge into it.
    fn flow(&mut self, c: &Code, l0: Vec<L>, out: &mut Flow) -> Result<(), Reject> {
        let rj = |pc: usize, why: String| Reject { code: c.addr, pc, why };
        let len = c.bclen();
        let nl = c.nlocals();
        let nslots = nl + c.nfree();
        // instruction starts
        let mut start = vec![false; len + 1];
        let mut pc = 0;
        let mut sites = 0;
        while pc < len {
            start[pc] = true;
            let o = c.op(pc);
            // (a record's W names its stubs by site, in the ROM a mask of
            // 23 bits: a code object with more doesn't fit, U10a #68)
            if o == op::FINALLY && matches!(c.a8(pc), FW_RETURN | FW_JUMP) {
                sites += 1;
                if sites > STUB_SITES {
                    return Err(rj(pc, format!("more than {STUB_SITES} finally sites with a stub")));
                }
            }
            if o >= op::COUNT {
                return Err(rj(pc, format!("opcode {o}")));
            }
            if matches!(o, op::PYDONE | op::FRAME_IN | op::FRAME_OUT) {
                return Err(rj(pc, format!("opcode {o} never in a cache")));
            }
            pc += self.op_len[o as usize] as usize;
        }
        if pc != len || len == 0 {
            return Err(rj(pc, "the last instruction runs past the bytecode, or there is none".into()));
        }
        let target = |t: u16| -> Result<usize, Reject> {
            let t = t as usize;
            if t >= len || !start[t] { Err(rj(t, format!("a target {t} not on an instruction"))) } else { Ok(t) }
        };
        let ex = c.extab();
        for &(s, e, h, _, _, _) in &ex {
            if s > e || e as usize > len || !start[s as usize] || (e as usize) < len && !start[e as usize] {
                return Err(rj(s as usize, "a try's range".into()));
            }
            target(h)?;
            // (every transfer back polls: a handler before its range's end
            // would loop a raise with none, #79)
            if h < e {
                return Err(rj(h as usize, "a handler before its range's end".into()));
            }
        }
        let is_gen = c.flags() & CF_GEN != 0;
        // (what code may use: CO_STACK less the VM's own spare cells)
        let limit = c.stack() as isize - CO_SPARE as isize;
        let mut work: BTreeSet<usize> = BTreeSet::new();
        let mut esc = std::mem::take(&mut out.esc);
        // reach pc with state st: joined into what's there
        let reach = |states: &mut BTreeMap<usize, St>, work: &mut BTreeSet<usize>, esc: &mut BTreeSet<u16>, from: usize, pc: usize, st: St| -> Result<(), Reject> {
            match states.get(&pc) {
                None => {
                    states.insert(pc, st);
                    work.insert(pc);
                }
                Some(old) => {
                    let j = join_st(old, &st, esc).map_err(|w| rj(from, format!("{w} (into {pc})")))?;
                    if j != *old {
                        states.insert(pc, j);
                        work.insert(pc);
                    }
                }
            }
            Ok(())
        };
        reach(&mut out.states, &mut work, &mut esc, 0, 0, St { s: Vec::new(), l: l0 })?;
        while let Some(pc) = work.pop_first() {
            let st = out.states[&pc].clone();
            let o = c.op(pc);
            let next = pc + self.op_len[o as usize] as usize;
            let before = st.s.len();
            let mut s = st.s.clone();
            let mut l = st.l.clone();
            let mut npop = 0usize;
            let mut lowest = s.len();
            macro_rules! pop {
                () => {{
                    npop += 1;
                    let k = match s.pop() {
                        Some(k) => k,
                        None => return Err(rj(pc, format!("opcode {o}: the stack underflows"))),
                    };
                    lowest = lowest.min(s.len());
                    k
                }};
            }
            macro_rules! popv {
                () => {{
                    let k = pop!();
                    if !k.object() {
                        return Err(rj(pc, format!("opcode {o} takes a {k:?} as a value")));
                    }
                    if let K::Fn(i) = k {
                        esc.insert(i);
                    }
                    k
                }};
            }
            macro_rules! need {
                ($k:expr, $want:pat) => {{
                    let k = $k;
                    if !matches!(k, $want) {
                        return Err(rj(pc, format!("opcode {o}: a {k:?} where a {} must be", stringify!($want))));
                    }
                    k
                }};
            }
            macro_rules! peek {
                ($d:expr) => {{
                    let d: usize = $d;
                    match s.len().checked_sub(1 + d) {
                        Some(i) => s[i].clone(),
                        None => return Err(rj(pc, format!("opcode {o}: the stack underflows"))),
                    }
                }};
            }
            macro_rules! name {
                ($n:expr) => {{
                    let n: u16 = $n;
                    if n as u32 >= self.nm_count {
                        return Err(rj(pc, format!("opcode {o}: name {n} past the names")));
                    }
                }};
            }
            macro_rules! fast {
                () => {{
                    let slot = c.a16(pc) as usize;
                    if slot >= nl {
                        return Err(rj(pc, format!("local {slot} of {nl}")));
                    }
                    slot
                }};
            }
            macro_rules! ns {
                () => {{
                    // a class body's names: its namespace, local 0, a dict
                    if l.first() != Some(&L::Dict) {
                        return Err(rj(pc, format!("opcode {o} without a namespace in local 0")));
                    }
                }};
            }
            let mut succ: Vec<(usize, Vec<K>)> = Vec::new();
            let mut falls = true;
            // (the jumps that poll when they go back, U10a-0b: JUMP_BACKWARD
            // always, the conditionals, FOR_ITER and SEND through op_jump's
            // compare; JUMP goes forward, and never polls)
            let polls = matches!(o, op::JUMP_BACKWARD | op::POP_JUMP_IF_FALSE | op::JUMP_IF_FALSE_OR_POP | op::JUMP_IF_TRUE_OR_POP | op::FOR_ITER | op::SEND);
            match o {
                op::LOAD_CONST => {
                    let k = c.a16(pc) as usize;
                    let Some(cn) = c.consts.get(k) else { return Err(rj(pc, format!("constant {k} of {}", c.consts.len()))) };
                    s.push(match cn {
                        Const::Str => K::Str,
                        Const::Tuple { n, names: true, .. } => K::KwNames(*n),
                        Const::Tuple { n, .. } => K::Tuple(Some(*n)),
                        Const::Imm(0) => K::Zero,
                        Const::Code(_) => {
                            out.loaded.insert(k as u16);
                            K::Val
                        }
                        // (a value: exec and <mkclass> check it, #53)
                        _ => K::Val,
                    });
                }
                op::LOAD_GLOBAL | op::STORE_GLOBAL => {
                    let at = c.a16(pc) as usize;
                    let gsl = c.u16(CO_GSL) as usize;
                    if at < gsl || at + GS_SIZE > c.raw.len() || (at - gsl) % GS_SIZE != 0 {
                        return Err(rj(pc, format!("global site {at} isn't one of the object's")));
                    }
                    if o == op::LOAD_GLOBAL { s.push(K::Val) } else { popv!(); }
                }
                op::DELETE_GLOBAL => name!(c.a16(pc)),
                op::LOAD_FAST => {
                    let slot = fast!();
                    s.push(match l[slot] {
                        L::Iter => K::Iter,
                        L::Dict => K::Dict,
                        // (a cell itself: a class body's __classcell__)
                        _ => K::Val,
                    });
                }
                op::STORE_FAST => {
                    let slot = fast!();
                    popv!();
                    l[slot] = L::Val;
                }
                op::DELETE_FAST => {
                    let slot = fast!();
                    if c.u16(c.names_at() + 2 * slot) == NAME_DOT0 {
                        return Err(rj(pc, format!("DELETE_FAST of .0 (slot {slot})")));
                    }
                    l[slot] = L::Val;
                }
                op::POP_TOP => { popv!(); }
                op::DUP_TOP => {
                    let k = peek!(0);
                    if !k.object() {
                        return Err(rj(pc, format!("DUP_TOP of a {k:?}")));
                    }
                    s.push(k);
                }
                op::DUP_TOP_TWO => {
                    let b = peek!(0);
                    let a = peek!(1);
                    if !(a.object() && b.object()) {
                        return Err(rj(pc, format!("DUP_TOP_TWO of {a:?} {b:?}")));
                    }
                    s.push(a);
                    s.push(b);
                }
                op::ROT_TWO => {
                    let b = pop!();
                    let a = pop!();
                    // (protocol cells don't move)
                    if !(a.object() && b.object()) {
                        return Err(rj(pc, format!("ROT_TWO of {a:?} {b:?}")));
                    }
                    s.push(b);
                    s.push(a);
                }
                op::ROT_THREE => {
                    let cc = pop!();
                    let b = pop!();
                    let a = pop!();
                    if !(a.object() && b.object() && cc.object()) {
                        return Err(rj(pc, format!("ROT_THREE of {a:?} {b:?} {cc:?}")));
                    }
                    s.push(cc);
                    s.push(a);
                    s.push(b);
                }
                op::BINARY => {
                    let b = c.a8(pc);
                    if b & 31 > B_OR || b & !31 & !B_INPLACE != 0 {
                        return Err(rj(pc, format!("BINARY {b}")));
                    }
                    popv!();
                    popv!();
                    s.push(K::Val);
                }
                op::NEG | op::POS | op::NOT | op::INVERT => {
                    popv!();
                    s.push(K::Val);
                }
                op::JUMP | op::JUMP_BACKWARD => {
                    // (JUMP never polls, so it may only go forward: a loop
                    // needs a back edge that does, #77)
                    let t = target(c.a16(pc))?;
                    if (o == op::JUMP) != (t > pc) {
                        return Err(rj(pc, format!("opcode {o} to {t}, the wrong way")));
                    }
                    succ.push((t, s.clone()));
                    falls = false;
                }
                op::POP_JUMP_IF_FALSE => {
                    popv!();
                    succ.push((target(c.a16(pc))?, s.clone()));
                }
                op::JUMP_IF_FALSE_OR_POP | op::JUMP_IF_TRUE_OR_POP => {
                    let k = peek!(0);
                    if !k.object() {
                        return Err(rj(pc, format!("a jump on a {k:?}")));
                    }
                    if let K::Fn(i) = k {
                        esc.insert(i);
                    }
                    succ.push((target(c.a16(pc))?, s.clone()));
                    s.pop();
                }
                op::CALL => {
                    let n = c.a8(pc) as usize;
                    let mut args = Vec::new();
                    for _ in 0..n {
                        args.push(popv!());
                    }
                    args.reverse();
                    let f = pop!();
                    match f {
                        K::Fn(k) => {
                            let ls: Vec<L> = args.iter().map(|a| match a { K::Iter => L::Iter, K::Dict => L::Dict, _ => L::Val }).collect();
                            let e = out.calls.entry(k).or_default();
                            e.seen = match e.seen.take() {
                                None => Some((n, ls)),
                                Some((m, old)) if m == n => Some((n, old.iter().zip(&ls).map(|(a, b)| a.join(*b)).collect())),
                                Some(_) => {
                                    esc.insert(k);
                                    None
                                }
                            };
                        }
                        k if !k.object() => return Err(rj(pc, format!("CALL of a {k:?}"))),
                        _ => {}
                    }
                    s.push(K::Val);
                }
                op::RETURN => {
                    if is_gen {
                        return Err(rj(pc, "RETURN in a generator's code".into()));
                    }
                    popv!();
                    falls = false;
                }
                op::GENRET => {
                    if !is_gen {
                        return Err(rj(pc, "GENRET outside a generator".into()));
                    }
                    popv!();
                    falls = false;
                }
                op::PRINT_EXPR => { popv!(); }
                op::MAKE_FUNCTION => {
                    let a = c.a16(pc);
                    let k = (a & MF_INDEX) as usize;
                    let Some(Const::Code(p)) = c.consts.get(k) else { return Err(rj(pc, format!("MAKE_FUNCTION of constant {k}"))) };
                    let p = *p;
                    if a & !(MF_INDEX | MF_DEFAULTS | MF_KWDEFAULTS) != 0 {
                        return Err(rj(pc, format!("MAKE_FUNCTION {a:#x}")));
                    }
                    let child = Code::read(self.mem, p, self.nm_count);
                    if a & MF_KWDEFAULTS != 0 {
                        let d = pop!();
                        let n = match d { K::KwDef(n) => Some(n), ref t => t.tuple_len() };
                        if n != Some(child.kwonly() as u16) {
                            return Err(rj(pc, format!("keyword-only defaults a {d:?} for {} keyword-only parameters", child.kwonly())));
                        }
                    }
                    if a & MF_DEFAULTS != 0 {
                        let d = pop!();
                        if !d.tuple_len().is_some_and(|n| n as usize <= child.nargs()) {
                            return Err(rj(pc, format!("defaults a {d:?} for {} parameters", child.nargs())));
                        }
                    }
                    out.makes.insert((pc, k as u16));
                    s.push(K::Fn(k as u16));
                }
                op::GET_ITER => {
                    popv!();
                    s.push(K::Iter);
                }
                op::FOR_ITER => {
                    need!(peek!(0), K::Iter);
                    let mut done = s.clone();
                    done.pop();
                    succ.push((target(c.a16(pc))?, done));
                    s.push(K::Val);
                }
                op::BUILD_LIST | op::BUILD_TUPLE => {
                    let n = c.a16(pc) as usize;
                    let mut zero = false;
                    for _ in 0..n {
                        let k = pop!();
                        if k == K::Zero && o == op::BUILD_TUPLE {
                            zero = true;
                        } else if !k.object() {
                            return Err(rj(pc, format!("opcode {o} takes a {k:?} as a value")));
                        } else if let K::Fn(i) = k {
                            esc.insert(i);
                        }
                    }
                    s.push(match o {
                        op::BUILD_LIST => K::List,
                        _ if zero => K::KwDef(n as u16),
                        _ => K::Tuple(Some(n as u16)),
                    });
                }
                op::BUILD_SET => {
                    let n = (c.a16(pc) & 0x7FFF) as usize;
                    for _ in 0..n {
                        popv!();
                    }
                    s.push(K::Set);
                }
                op::BUILD_MAP => {
                    let n = c.a16(pc);
                    if n & 0x8000 != 0 {
                        return Err(rj(pc, format!("BUILD_MAP {n:#x}")));
                    }
                    for _ in 0..2 * n as usize {
                        popv!();
                    }
                    s.push(K::Dict);
                }
                op::SUBSCR => {
                    popv!();
                    popv!();
                    s.push(K::Val);
                }
                op::STORE_SUBSCR => {
                    popv!();
                    popv!();
                    popv!();
                }
                op::DELETE_SUBSCR => {
                    popv!();
                    popv!();
                }
                op::UNPACK_SEQUENCE => {
                    let n = c.a16(pc) as usize;
                    popv!();
                    for _ in 0..n {
                        s.push(K::Val);
                    }
                }
                op::UNPACK_EX => {
                    let a = c.a16(pc) as usize;
                    popv!();
                    for _ in 0..(a & 0xFF) + (a >> 8) + 1 {
                        s.push(K::Val);
                    }
                }
                op::BUILD_SLICE => {
                    let n = c.a8(pc) as usize;
                    if n != 2 && n != 3 {
                        return Err(rj(pc, format!("BUILD_SLICE {n}")));
                    }
                    for _ in 0..n {
                        popv!();
                    }
                    s.push(K::Val);
                }
                op::LIST_APPEND => {
                    let d = c.a8(pc) as usize;
                    popv!();
                    need!(peek!(d), K::List);
                }
                op::SET_ADD => {
                    let d = c.a8(pc) as usize;
                    popv!();
                    need!(peek!(d), K::Set);
                }
                op::MAP_ADD => {
                    let d = c.a8(pc) as usize;
                    popv!();
                    popv!();
                    need!(peek!(d), K::Dict);
                }
                op::LOAD_ATTR => {
                    name!(c.a16(pc));
                    popv!();
                    s.push(K::Val);
                }
                op::LOAD_METHOD => {
                    name!(c.a16(pc));
                    popv!();
                    s.push(K::Meth);
                    s.push(K::Meth0);
                }
                op::STORE_ATTR => {
                    name!(c.a16(pc));
                    popv!();
                    popv!();
                }
                op::DELETE_ATTR => {
                    name!(c.a16(pc));
                    popv!();
                }
                op::CALL_KW => {
                    let n = c.a8(pc) as usize;
                    let names = pop!();
                    let K::KwNames(k) = names else { return Err(rj(pc, format!("CALL_KW's names a {names:?}"))) };
                    if k as usize > n {
                        return Err(rj(pc, format!("{k} names for {n} values")));
                    }
                    for _ in 0..n {
                        popv!();
                    }
                    popv!();
                    s.push(K::Val);
                }
                op::CALL_METHOD | op::CALL_METHOD_KW => {
                    let n = c.a8(pc) as usize;
                    if o == op::CALL_METHOD_KW {
                        let names = pop!();
                        let K::KwNames(k) = names else { return Err(rj(pc, format!("CALL_METHOD_KW's names a {names:?}"))) };
                        if k as usize > n {
                            return Err(rj(pc, format!("{k} names for {n} values")));
                        }
                    }
                    for _ in 0..n {
                        popv!();
                    }
                    need!(pop!(), K::Meth0);
                    need!(pop!(), K::Meth);
                    s.push(K::Val);
                }
                op::LIST_TO_TUPLE => {
                    need!(pop!(), K::List);
                    s.push(K::Tuple(None));
                }
                op::SET_CONSTS => {
                    need!(pop!(), K::Tuple(_) | K::KwNames(_));
                    s.push(K::Set);
                }
                op::CALL_EX => {
                    let cx = c.a8(pc);
                    if cx & !(CX_DICT | CX_METHOD) != 0 {
                        return Err(rj(pc, format!("CALL_EX {cx}")));
                    }
                    if cx & CX_DICT != 0 {
                        need!(pop!(), K::Dict);
                    }
                    need!(pop!(), K::List);
                    if cx & CX_METHOD != 0 {
                        need!(pop!(), K::Meth0);
                        need!(pop!(), K::Meth);
                    } else {
                        popv!();
                    }
                    s.push(K::Val);
                }
                op::STAR_EXTEND => {
                    popv!();
                    need!(peek!(0), K::List);
                }
                op::DICT_MERGE => {
                    let cx = c.a8(pc);
                    if cx & !(CX_DICT | CX_METHOD | CX_PAIR) != 0 {
                        return Err(rj(pc, format!("DICT_MERGE {cx}")));
                    }
                    if cx & CX_PAIR != 0 {
                        popv!();
                        need!(pop!(), K::Str);
                    } else {
                        popv!();
                    }
                    need!(peek!(0), K::Dict);
                }
                op::LOAD_DEREF | op::STORE_DEREF | op::DELETE_DEREF => {
                    let slot = c.a16(pc) as usize;
                    if l.get(slot) != Some(&L::Cell) {
                        return Err(rj(pc, format!("opcode {o} of slot {slot}, not a cell")));
                    }
                    match o {
                        op::LOAD_DEREF => s.push(K::Val),
                        op::STORE_DEREF => { popv!(); }
                        _ => {}
                    }
                }
                op::LOAD_CLASSDEREF => {
                    ns!();
                    let slot = c.a16(pc) as usize;
                    if slot < nl || slot >= nslots || l[slot] != L::Cell {
                        return Err(rj(pc, format!("LOAD_CLASSDEREF of slot {slot}, not a free cell")));
                    }
                    s.push(K::Val);
                }
                op::MAKE_CELLS => {
                    let k = c.a16(pc);
                    if k != 0xFFFF {
                        let Some(Const::Tuple { ints: Some(v), .. }) = c.consts.get(k as usize) else { return Err(rj(pc, "MAKE_CELLS's constant".into())) };
                        for &slot in v {
                            if slot as usize >= nl {
                                return Err(rj(pc, format!("MAKE_CELLS of slot {slot} past the locals")));
                            }
                            l[slot as usize] = L::Cell;
                        }
                    }
                }
                op::YIELD_VALUE => {
                    if !is_gen {
                        return Err(rj(pc, "YIELD_VALUE outside a generator".into()));
                    }
                    popv!();
                    s.push(K::Val);
                }
                op::SEND => {
                    if !is_gen {
                        return Err(rj(pc, "SEND outside a generator".into()));
                    }
                    popv!();
                    // (sent to: an iterator; ts_next jumps through what
                    // isn't a generator's: #69.2)
                    need!(peek!(0), K::Iter);
                    let mut done = s.clone();
                    done.pop();
                    done.push(K::Val);
                    succ.push((target(c.a16(pc))?, done));
                    s.push(K::Val);
                }
                op::RAISE => {
                    let n = c.a8(pc) as usize;
                    if n > 2 {
                        return Err(rj(pc, format!("RAISE {n}")));
                    }
                    for _ in 0..n {
                        popv!();
                    }
                    falls = false;
                }
                op::RERAISE => {
                    need!(pop!(), K::Exc);
                    falls = false;
                }
                op::PUSH_EXC => {
                    need!(pop!(), K::Exc);
                    s.push(K::Prev);
                    s.push(K::Exc);
                }
                op::POP_EXCEPT => {
                    let k = c.a8(pc);
                    match k {
                        0 => { need!(pop!(), K::Prev | K::RecPrev | K::Exc); }
                        1 => {
                            let v = pop!();
                            need!(pop!(), K::Prev | K::RecPrev | K::Exc);
                            s.push(v);
                        }
                        _ => return Err(rj(pc, format!("POP_EXCEPT {k}"))),
                    }
                }
                op::EXC_MATCH => {
                    popv!();
                    popv!();
                    s.push(K::Val);
                }
                op::FINALLY => {
                    let fw = c.a8(pc);
                    let stub = u16::from_le_bytes([c.u8(c.bc() + pc + 2), c.u8(c.bc() + pc + 3)]);
                    let w = match fw {
                        FW_NORMAL => W { plain: true, stubs: vec![] },
                        FW_EXC => {
                            need!(pop!(), K::Exc);
                            W { plain: true, stubs: vec![] }
                        }
                        FW_RETURN | FW_JUMP => {
                            if fw == FW_RETURN {
                                popv!();
                            }
                            target(stub)?;
                            W { plain: false, stubs: vec![stub] }
                        }
                        _ => return Err(rj(pc, format!("FINALLY {fw}"))),
                    };
                    s.extend([K::RecPrev, K::RecX, K::RecW(w)]);
                }
                op::END_FINALLY => {
                    let w = pop!();
                    let K::RecW(w) = w else { return Err(rj(pc, format!("END_FINALLY on a {w:?}"))) };
                    need!(pop!(), K::RecX);
                    need!(pop!(), K::RecPrev);
                    for &t in &w.stubs {
                        // (END_FINALLY's jump doesn't poll: its stubs come
                        // after it, #79)
                        if t as usize <= pc {
                            return Err(rj(pc, format!("END_FINALLY's stub {t} at or before it")));
                        }
                        let mut at = s.clone();
                        at.push(K::Val);
                        succ.push((target(t)?, at));
                    }
                    // (False: on; True: X raised again, no edge but the raise's)
                    falls = w.plain;
                }
                op::POP_FINALLY => {
                    let k = c.a8(pc);
                    let v = match k {
                        0 => None,
                        1 => Some(popv!()),
                        _ => return Err(rj(pc, format!("POP_FINALLY {k}"))),
                    };
                    need!(pop!(), K::RecW(_));
                    need!(pop!(), K::RecX);
                    need!(pop!(), K::RecPrev);
                    if let Some(v) = v {
                        s.push(v);
                    }
                }
                op::LOAD_NAME | op::STORE_NAME | op::DELETE_NAME => {
                    ns!();
                    name!(c.a16(pc));
                    match o {
                        op::LOAD_NAME => s.push(K::Val),
                        op::STORE_NAME => { popv!(); }
                        _ => {}
                    }
                }
                op::BEFORE_WITH => {
                    popv!();
                    s.push(K::Val);
                    s.push(K::Val);
                    s.push(K::Val);
                }
                op::WITH_EXIT => {
                    // [exit m REC] -> the same (exit(m, ...) called)
                    need!(peek!(0), K::RecW(_));
                    need!(peek!(1), K::RecX);
                    need!(peek!(2), K::RecPrev);
                    if !peek!(3).object() || !peek!(4).object() {
                        return Err(rj(pc, "WITH_EXIT's exit and m".into()));
                    }
                }
                op::NOP => {}
                op::CONVERT => {
                    let k = c.a8(pc);
                    if !matches!(k, b's' | b'r' | b'a') {
                        return Err(rj(pc, format!("CONVERT {k}")));
                    }
                    popv!();
                    s.push(K::Str);
                }
                op::FORMAT => {
                    let k = c.a8(pc);
                    match k {
                        0 => { popv!(); }
                        1 => {
                            popv!();
                            popv!();
                        }
                        _ => return Err(rj(pc, format!("FORMAT {k}"))),
                    }
                    s.push(K::Str);
                }
                op::BUILD_STRING => {
                    let n = c.a16(pc) as usize;
                    for _ in 0..n {
                        need!(pop!(), K::Str);
                    }
                    s.push(K::Str);
                }
                _ => return Err(rj(pc, format!("opcode {o} has no rule"))),
            }
            let _ = npop;
            let high = (before + peak(o)).max(s.len());
            if high as isize > limit {
                return Err(rj(pc, format!("depth {high} past CO_STACK - CO_SPARE = {limit}")));
            }
            out.highest = out.highest.max(high);
            // exception edges: from an instruction that may raise, to the
            // handler of every try around it, the stack cut to its depth
            // (nothing under that depth touched yet) and the exception on
            // it; the locals as before or after
            macro_rules! raise_at {
                ($at:expr, $low:expr, $cut:expr, $hl:expr) => {{
                    let at: usize = $at;
                    for &(xs, xe, h, d, _, _) in &ex {
                        if (xs as usize) <= at && at < xe as usize {
                            let d = d as usize;
                            if $low < d {
                                return Err(rj(pc, format!("opcode {o}: the stack at {} under the handler's depth {d} (raising at {at})", $low)));
                            }
                            let mut hs = $cut[..d].to_vec();
                            hs.push(K::Exc);
                            reach(&mut out.states, &mut work, &mut esc, pc, h as usize, St { s: hs, l: $hl.clone() })?;
                        }
                    }
                }};
            }
            if raises(o) {
                let hl: Vec<L> = st.l.iter().zip(&l).map(|(a, b)| a.join(*b)).collect();
                raise_at!(pc, lowest, st.s, hl);
            }
            if falls {
                if next >= len {
                    return Err(rj(pc, "falls off the end".into()));
                }
                succ.push((next, s));
            }
            for (i, (t, ks)) in succ.into_iter().enumerate() {
                // a jump back polls Ctrl-C where it lands (op_jump, U10a-0b):
                // a raise there, in the target's tries, with the jump's
                // state. (A jump's own edge is its first; a fall-through
                // never polls: #69.4)
                if polls && i == 0 && t <= pc {
                    raise_at!(t, ks.len(), ks, l.clone());
                }
                reach(&mut out.states, &mut work, &mut esc, pc, t, St { s: ks, l: l.clone() })?;
            }
        }
        out.esc = esc;
        Ok(())
    }
}

/// Every code object in the emulator's heap (banks $07 up), by walking the
/// objects (gc.s: packed, each its header's size).
pub fn heap_codes<M: Mem>(m: &mut M, hp_end: u8, hp_ptr: u32) -> Vec<u32> {
    let mut out = Vec::new();
    for bank in 7u32..hp_end as u32 {
        let end = if bank == hp_ptr >> 16 { hp_ptr & 0xFFFF } else { 0xFFFC };
        let mut o = 0u32;
        while o + 4 <= end {
            let a = bank << 16 | o;
            let size = m.rd16(a + 2) as u32;
            if size < 4 {
                break;
            }
            if m.rd(a) == TY_CODE {
                out.push(a);
            }
            o += size;
        }
        if bank > hp_ptr >> 16 {
            break;
        }
    }
    out
}

/// The code constants of a code object (its children's addresses).
pub fn children<M: Mem>(m: &mut M, addr: u32) -> Vec<u32> {
    let c = Code::read(m, addr, u32::MAX);
    c.consts.iter().filter_map(|k| if let Const::Code(p) = k { Some(*p) } else { None }).collect()
}

/// bi_names (objects.s), read out of the ROM image: which builtins are
/// hidden (a name `<...>` no program can spell).
pub fn hidden_builtins(names: &[u8]) -> Vec<bool> {
    let mut out = Vec::new();
    let mut i = 0;
    while out.len() < BI_N as usize && i < names.len() {
        let n = names[i] as usize;
        out.push(names.get(i + 1) == Some(&b'<'));
        i += 1 + n;
    }
    out
}

/// A code object's bytecode, one instruction a line (pc, opcode, its
/// operand bytes), and its exception table: for a reject's report.
pub fn disasm(c: &Code, op_len: &OpLen) -> String {
    let mut s = String::new();
    let nl = c.nlocals();
    s.push_str(&format!("nargs {} nlocals {nl} names {:x?} cells {:?} frees {:x?}\n", c.nargs(),
        (0..nl).map(|i| c.u16(c.names_at() + 2 * i)).collect::<Vec<_>>(),
        (0..c.ncell()).map(|i| c.cell(i)).collect::<Vec<_>>(),
        (0..c.nfree()).map(|i| c.free(i)).collect::<Vec<_>>()));
    for (i, k) in c.consts.iter().enumerate() {
        if let Const::Code(p) = k {
            s.push_str(&format!("const {i}: code ${p:06X}\n"));
        }
    }
    let mut pc = 0;
    while pc < c.bclen() {
        let o = c.op(pc);
        let n = op_len.get(o as usize).copied().unwrap_or(1).max(1) as usize;
        let ops: Vec<String> = (1..n).map(|i| format!("{:02x}", c.u8(c.bc() + pc + i))).collect();
        s.push_str(&format!("{pc:5} {o:3} {}\n", ops.join(" ")));
        pc += n;
    }
    for e in c.extab() {
        s.push_str(&format!("try {:?}\n", e));
    }
    let at = c.u16(CO_EXTAB) as usize;
    s.push_str(&format!("extab at {at}: {:02x?}\n", &c.raw[at..c.raw.len().min(at + 64)]));
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    /// op_len and bi_names out of the ROM image (assembled once).
    fn rom() -> &'static (OpLen, Vec<bool>) {
        static R: std::sync::OnceLock<(OpLen, Vec<bool>)> = std::sync::OnceLock::new();
        R.get_or_init(|| {
            let img = crate::asm::assemble(crate::rom::SOURCE, 0xFC_0000, 0x4_0000, 0xFF).unwrap();
            let at = (img.symbols["op_len"] - 0xFC_0000) as usize;
            let mut t = [0u8; op::COUNT as usize];
            t.copy_from_slice(&img.bytes[at..at + op::COUNT as usize]);
            let bn = (img.symbols["bi_names"] - 0xFC_0000) as usize;
            (t, hidden_builtins(&img.bytes[bn..bn + 2048]))
        })
    }

    /// A code object as the compiler lays one out, in a memory image of
    /// banks $00-$07, at $07:0000; `heap` more objects after it (their
    /// offsets from $07:8000 are their cells).
    #[derive(Clone)]
    struct Mk {
        nargs: u8,
        nlocals: u8,
        stack: u8,
        flags: u8,
        consts: Vec<u32>,
        bc: Vec<u8>,
        extab: Vec<[u16; 5]>,
        heap: Vec<u8>,
        /// its bank: $07 for the host alone; the emulator's top RAM bank
        /// for the ROM's verdict (rom_verdict), where the heap isn't
        bank: u32,
        /// CO_NFREE's byte alone (no free table: run_crafted's exec pin)
        nfree: u8,
    }

    impl Mk {
        fn new(stack: u8, consts: &[u32], bc: &[u8]) -> Mk {
            Mk { nargs: 0, nlocals: 0, stack, flags: 0, consts: consts.to_vec(), bc: bc.to_vec(), extab: vec![], heap: vec![], bank: 7, nfree: 0 }
        }
        fn at(&self) -> u32 { self.bank << 16 }
        fn heap_at(&self) -> u32 { self.bank << 16 | 0x8000 }
        /// A code object in the heap (its own heap none): its cell.
        fn child(&mut self, c: &Mk) -> u32 {
            let a = self.heap_at() + self.heap.len() as u32;
            self.heap.extend(c.bytes().0);
            while self.heap.len() % 4 != 0 {
                self.heap.push(0);
            }
            a
        }
        /// A str object in the heap: its cell.
        fn str(&mut self, s: &str) -> u32 {
            let a = self.heap_at() + self.heap.len() as u32;
            let size = (8 + s.len() + 3) & !3;
            let mut o = vec![0u8; size];
            o[0] = TY_STR;
            o[2..4].copy_from_slice(&(size as u16).to_le_bytes());
            o[4..6].copy_from_slice(&(s.len() as u16).to_le_bytes());
            o[8..8 + s.len()].copy_from_slice(s.as_bytes());
            self.heap.extend(o);
            a
        }
        /// The object's bytes, and its heap's.
        fn bytes(&self) -> (Vec<u8>, Vec<u8>) {
            let nl = self.nlocals as usize;
            let names = CO_CONSTS + 4 * self.consts.len();
            let bc = names + 2 * nl;
            let lines = bc + self.bc.len();
            let extab = lines + 4;
            let gsl = extab + 2 + 10 * self.extab.len();
            let size = gsl;
            let mut o = vec![0u8; size];
            o[0] = TY_CODE;
            o[2..4].copy_from_slice(&(size as u16).to_le_bytes());
            o[CO_VERSION] = 8;
            o[CO_NARGS] = self.nargs;
            o[CO_NLOCALS] = self.nlocals;
            o[CO_STACK] = self.stack;
            o[CO_NCONSTS..CO_NCONSTS + 2].copy_from_slice(&(self.consts.len() as u16).to_le_bytes());
            o[CO_BC..CO_BC + 2].copy_from_slice(&(bc as u16).to_le_bytes());
            o[CO_FLAGS] = self.flags;
            o[CO_NFREE] = self.nfree;
            o[CO_BCLEN..CO_BCLEN + 2].copy_from_slice(&(self.bc.len() as u16).to_le_bytes());
            o[CO_LINES..CO_LINES + 2].copy_from_slice(&(lines as u16).to_le_bytes());
            o[CO_EXTAB..CO_EXTAB + 2].copy_from_slice(&(extab as u16).to_le_bytes());
            o[CO_GSL..CO_GSL + 2].copy_from_slice(&(gsl as u16).to_le_bytes());
            for (i, k) in self.consts.iter().enumerate() {
                o[CO_CONSTS + 4 * i..CO_CONSTS + 4 * i + 4].copy_from_slice(&k.to_le_bytes());
            }
            o[bc..bc + self.bc.len()].copy_from_slice(&self.bc);
            o[lines + 2] = 1;
            o[extab..extab + 2].copy_from_slice(&(self.extab.len() as u16).to_le_bytes());
            for (i, e) in self.extab.iter().enumerate() {
                for (j, w) in e.iter().enumerate() {
                    let at = extab + 2 + 10 * i + 2 * j;
                    o[at..at + 2].copy_from_slice(&w.to_le_bytes());
                }
            }
            (o, self.heap.clone())
        }
        fn image(&self) -> Vec<u8> {
            let (o, h) = self.bytes();
            let mut mem = vec![0u8; (self.bank as usize + 1) << 16];
            let (at, hp) = (self.at() as usize, self.heap_at() as usize);
            mem[at..at + o.len()].copy_from_slice(&o);
            mem[hp..hp + h.len()].copy_from_slice(&h);
            mem
        }
        /// The verifier's verdict on it, as a module's code.
        fn verify(&self) -> Result<(), Reject> {
            let mem = self.image();
            let mut rd = |a: u32| mem[a as usize];
            let (lens, hidden) = rom();
            let mut v = Verifier::new(&mut rd, *lens, 400, hidden.clone());
            v.module(self.at())
        }
        /// The host's verdict and the ROM's (verify.s tv_module_l), on the
        /// same bytes in the emulator's top RAM bank: they must agree.
        fn verdicts(&self) -> (Result<(), Reject>, bool) {
            let mut r = crate::threadsnake::Repl::boot().unwrap();
            rom_verdicts(&mut r, self)
        }
    }

    /// `m0` placed in `r`'s top RAM bank (past the heap's use), its heap
    /// cells rebased: the copy, as placed.
    fn place(r: &mut crate::threadsnake::Repl, m0: &Mk) -> Mk {
        use crate::cpu::Bus;
        let dp = crate::rom::TS_DP as u32;
        let mut m = m0.clone();
        m.bank = r.m.sys.read(dp + 0x40) as u32 - 1;
        let shift = |c: u32| if c & 3 == 0 && c >> 16 == m0.bank && c & 0x8000 != 0 { (m.bank << 16) | (c & 0xFFFF) } else { c };
        m.consts = m0.consts.iter().map(|&c| shift(c)).collect();
        let (o, h) = m.bytes();
        for (i, b) in o.iter().enumerate() { r.m.sys.write(m.at() + i as u32, *b); }
        for (i, b) in h.iter().enumerate() { r.m.sys.write(m.heap_at() + i as u32, *b); }
        m
    }

    /// `m` run as a REPL line's code, unverified (swapped in for the line's
    /// own at vm_run's entry): what it prints. The run-time checks' pins:
    /// code no compiler makes, as a crafted cache could hold.
    fn run_crafted(m: &Mk) -> String {
        use crate::cpu::Bus;
        let mut r = crate::threadsnake::Repl::boot().unwrap();
        let m = place(&mut r, m);
        let img = crate::asm::assemble(crate::rom::SOURCE, 0xFC_0000, 0x4_0000, 0xFF).unwrap();
        let run = img.symbols["vm_run"];
        for c in b"0\r" {
            r.press(*c);
        }
        let dp = crate::rom::TS_DP as u32;
        let mut swapped = false;
        for _ in 0..200_000_000u64 {
            if (r.m.cpu.pbr as u32) << 16 | r.m.cpu.pc as u32 == run {
                for (i, b) in m.at().to_le_bytes().iter().enumerate() {
                    r.m.sys.write(dp + 0x30 + i as u32, *b);
                }
                swapped = true;
                break;
            }
            r.m.cpu.step(&mut r.m.sys);
        }
        assert!(swapped, "never reached vm_run");
        r.frames(300);
        r.exec("0", 600).map(|o| o.text).unwrap_or_else(|e| format!("(no prompt) {e}"))
    }

    /// `m0` placed in `r`'s top RAM bank: the host's verdict, and the ROM's.
    fn rom_verdicts(r: &mut crate::threadsnake::Repl, m0: &Mk) -> (Result<(), Reject>, bool) {
        use crate::cpu::Bus;
        let dp = crate::rom::TS_DP as u32;
        let m = place(r, m0);
        let nm = r.m.sys.read(dp + 0xAA) as u32 | (r.m.sys.read(dp + 0xAB) as u32) << 8;
        let (lens, hidden) = rom();
        let host = {
            let mut rd = |a: u32| r.m.sys.read(a);
            let mut v = Verifier::new(&mut rd, *lens, nm, hidden.clone());
            v.fresh = true;
            v.module(m.at())
        };
        for (i, b) in m.at().to_le_bytes().iter().enumerate() { r.m.sys.write(dp + 0x30 + i as u32, *b); }
        let img = crate::asm::assemble(crate::rom::SOURCE, 0xFC_0000, 0x4_0000, 0xFF).unwrap();
        let c = r.call(img.symbols["tv_module_l"], 1, 20_000_000).unwrap();
        (host, c.p & 1 == 0)
    }

    fn int(n: u32) -> u32 {
        n << 1 | 1
    }

    /// Every crafted case here, through the ROM's verifier too: the same
    /// verdict as the host's (U10a's differential, #58 (3)).
    #[test]
    fn the_rom_verifier_agrees_on_the_crafted_cases() {
        let mut r = crate::threadsnake::Repl::boot().unwrap();
        for (name, m) in crafted() {
            let (host, rom) = rom_verdicts(&mut r, &m);
            assert_eq!(host.is_ok(), rom, "{name}: host {host:?}, ROM {}", if rom { "passes" } else { "rejects" });
        }
    }

    /// The crafted code objects the tests below build, by name.
    fn crafted() -> Vec<(&'static str, Mk)> {
        let mut v = vec![
            ("plain", Mk::new(3, &[C_NONE], &[op::LOAD_CONST, 0, 0, op::RETURN])),
            ("end_finally_on_values", Mk::new(5, &[C_NONE, int(30000)], &[op::LOAD_CONST, 0, 0, op::LOAD_CONST, 0, 0, op::LOAD_CONST, 1, 0, op::END_FINALLY, op::LOAD_CONST, 0, 0, op::RETURN])),
            ("past_co_stack", Mk::new(3, &[C_NONE], &[op::LOAD_CONST, 0, 0, op::LOAD_CONST, 0, 0, op::POP_TOP, op::RETURN])),
            ("within_co_stack", Mk::new(4, &[C_NONE], &[op::LOAD_CONST, 0, 0, op::LOAD_CONST, 0, 0, op::POP_TOP, op::RETURN])),
            ("under_a_handler", Mk {
                extab: vec![[0, 9, 9, 1 | 2 << 8, 0xFFFF]],
                ..Mk::new(4, &[C_NONE], &[op::LOAD_CONST, 0, 0, op::POP_TOP, op::LOAD_CONST, 0, 0, op::CALL, 0, op::POP_EXCEPT, 1, op::RERAISE])
            }),
        ];
        let mut m = Mk::new(4, &[], &[]);
        let s = m.str("abc");
        m.consts = vec![s, C_NONE];
        m.bc = vec![op::LOAD_CONST, 0, 0, op::LOAD_CONST, 1, 0, op::LIST_APPEND, 0, op::RETURN];
        v.push(("list_append_on_a_str", m.clone()));
        m.bc = vec![op::BUILD_LIST, 0, 0, op::LOAD_CONST, 1, 0, op::LIST_APPEND, 0, op::RETURN];
        v.push(("list_append_on_a_list", m));
        // one finally body fed by n FINALLY 3 sites; the sites from `bad`
        // on name a stub that appends to a value
        v.push(("20 sites, 16 on bad", sites(20, 16)));
        v.push(("20 sites, all good", sites(20, 20)));
        v.push(("23 sites", sites(23, 23)));
        v.push(("24 sites: past the bound", sites(24, 24)));
        // #69.1: a with's peaks, BEFORE_WITH's +3 and WITH_EXIT's +5, need
        // CO_STACK - CO_SPARE; the spare cells are the VM's
        let bw = [op::LOAD_CONST, 0, 0, op::BEFORE_WITH, op::NOP, op::POP_TOP, op::POP_TOP, op::POP_TOP, op::LOAD_CONST, 0, 0, op::RETURN];
        v.push(("BEFORE_WITH's peak in the spare", Mk::new(5, &[C_NONE], &bw)));
        v.push(("BEFORE_WITH's peak inside", Mk::new(6, &[C_NONE], &bw)));
        let we = [op::LOAD_CONST, 0, 0, op::LOAD_CONST, 0, 0, op::FINALLY, FW_NORMAL, 0, 0, op::WITH_EXIT, op::NOP, op::END_FINALLY, op::POP_TOP, op::POP_TOP, op::LOAD_CONST, 0, 0, op::RETURN];
        v.push(("WITH_EXIT's peak in the spare", Mk::new(11, &[C_NONE], &we)));
        v.push(("WITH_EXIT's peak inside", Mk::new(12, &[C_NONE], &we)));
        // #79: two loops with no poll; each passed every other rule
        // (END_FINALLY's stub back to L: depth 1 there on both edges)
        v.push(("END_FINALLY's stub behind it", Mk::new(5, &[C_NONE], &[op::LOAD_CONST, 0, 0, op::POP_TOP, op::FINALLY, FW_JUMP, 3, 0, op::END_FINALLY])));
        // (a handler at its own range's start: L: POP_TOP; raise ValueError)
        v.push(("a handler before its range's end", Mk {
            extab: vec![[3, 9, 3, 0, 0xFFFF]],
            ..Mk::new(4, &[C_NONE, C_EXC], &[op::LOAD_CONST, 0, 0, op::POP_TOP, op::LOAD_CONST, 1, 0, op::RAISE, 1])
        }));
        // #69.2: SEND to a non-iterator, from a generator's code
        v.push(("SEND to an int", send(false)));
        v.push(("SEND to an iterator", send(true)));
        v
    }

    /// A module calling a generator function whose code SENDs to 5 (or to
    /// iter(5)'s kind: GET_ITER).
    fn send(iter: bool) -> Mk {
        let g = if iter { op::GET_ITER } else { op::NOP };
        // 0 LOAD_CONST 5; 3 g; 4 LOAD_CONST None; 7 SEND 17; 10 POP_TOP;
        // 11 LOAD_CONST None; 14 JUMP_BACKWARD 7; 17 POP_TOP; LOAD_CONST None; GENRET
        let child = Mk {
            flags: CF_GEN,
            ..Mk::new(4, &[C_NONE, int(5)], &[op::LOAD_CONST, 1, 0, g, op::LOAD_CONST, 0, 0, op::SEND, 17, 0, op::POP_TOP, op::LOAD_CONST, 0, 0, op::JUMP_BACKWARD, 7, 0, op::POP_TOP, op::LOAD_CONST, 0, 0, op::GENRET])
        };
        let mut m = Mk::new(3, &[], &[op::MAKE_FUNCTION, 1, 0, op::CALL, 0, op::RETURN]);
        let c = m.child(&child);
        m.consts = vec![C_NONE, c];
        m
    }

    /// #53 52.1b: `<mkclass>` a cache can reach (its immediate) checks its
    /// arguments as a builtin's: type()'s three, and a code object.
    #[test]
    fn mkclass_checks_its_arguments() {
        let mkclass = C_BUILTIN + 4 * 53;
        let call = |extra: &[u8], consts: &dyn Fn(&mut Mk) -> Vec<u32>| {
            let mut m = Mk::new(8, &[], &[]);
            m.consts = consts(&mut m);
            m.bc = [&[op::LOAD_CONST, 0, 0, op::LOAD_CONST, 1, 0, op::LOAD_CONST, 2, 0, op::BUILD_MAP, 0, 0][..], extra, &[op::CALL, 4, op::POP_TOP, op::LOAD_CONST, 3, 0, op::RETURN]].concat();
            run_crafted(&m)
        };
        // (code: None)
        let out = call(&[op::LOAD_CONST, 3, 0], &|m| { let x = m.str("X"); vec![mkclass, x, int(5), C_NONE] });
        assert!(out.contains("TypeError: <mkclass>() argument 4 must be code, not NoneType"), "{out:?}");
        // (bases: 5, code a code object)
        let body = Mk::new(3, &[C_NONE], &[op::LOAD_CONST, 0, 0, op::RETURN]);
        let out = call(&[op::LOAD_CONST, 4, 0], &|m| { let x = m.str("X"); let c = m.child(&body); vec![mkclass, x, int(5), C_NONE, c] });
        assert!(out.contains("TypeError: type.__new__() argument 2 must be tuple, not int"), "{out:?}");
        // (three arguments, as type()'s)
        let mut m = Mk::new(8, &[], &[]);
        let x = m.str("X");
        m.consts = vec![mkclass, x, C_NONE];
        m.bc = vec![op::LOAD_CONST, 0, 0, op::LOAD_CONST, 1, 0, op::LOAD_CONST, 2, 0, op::LOAD_CONST, 2, 0, op::CALL, 3, op::RETURN];
        assert!(run_crafted(&m).contains("TypeError: type.__new__() argument 2 must be tuple, not NoneType"));
    }

    /// #53 52.2: exec() runs only a module's code object; a function's (a
    /// parameter), a class body's, a generator's or a closure's needs a frame
    /// exec can't give it.
    #[test]
    fn exec_runs_only_a_modules_code() {
        let exec = C_BUILTIN + 4 * 40;
        let print = C_BUILTIN;
        let run = |child: &Mk| {
            let mut m = Mk::new(4, &[], &[op::LOAD_CONST, 0, 0, op::LOAD_CONST, 1, 0, op::CALL, 1, op::RETURN]);
            let c = m.child(child);
            m.consts = vec![exec, c];
            run_crafted(&m)
        };
        let prints = [op::LOAD_CONST, 0, 0, op::LOAD_CONST, 1, 0, op::CALL, 1, op::POP_TOP, op::LOAD_CONST, 2, 0, op::RETURN];
        let ok = Mk::new(4, &[print, int(42), C_NONE], &prints);
        assert!(run(&ok).contains("42\n"), "{:?}", run(&ok));
        for (what, bad) in [
            ("a parameter", Mk { nargs: 1, nlocals: 1, ..ok.clone() }),
            ("a generator", Mk { flags: CF_GEN, ..ok.clone() }),
            ("*args", Mk { flags: CF_VARARGS, nlocals: 1, ..ok.clone() }),
            ("a closure", Mk { nfree: 1, ..ok.clone() }),
        ] {
            let out = run(&bad);
            assert!(out.contains("TypeError: exec() and eval() run a module's code object, not a function's"), "{what}: {out:?}");
            assert!(!out.contains("42"), "{what}: it ran: {out:?}");
        }
    }

    /// #14's lint, the host's half (verify.s asserts its tables have
    /// OP_COUNT entries): every opcode has a rule here, and op_len's table
    /// is as long as the opcodes.
    #[test]
    fn every_opcode_has_a_rule() {
        let (lens, _) = rom();
        assert_eq!(lens.len(), op::COUNT as usize);
        for o in 0..op::COUNT {
            let n = lens[o as usize] as usize;
            assert!(n >= 1, "opcode {o}'s length");
            let mut bc = vec![o];
            bc.resize(n, 0);
            bc.extend([op::LOAD_CONST, 0, 0, op::RETURN]);
            if let Err(e) = Mk::new(8, &[C_NONE], &bc).verify() {
                assert!(!e.why.contains("has no rule"), "opcode {o}: {e:?}");
            }
        }
    }

    /// #93.2 (U10b-1): `<imp>` and `<impstar>`, which a cache reaches
    /// through their allowed immediates, check their arguments.
    #[test]
    fn imp_and_impstar_check_their_arguments() {
        let (imp, star) = (C_BUILTIN + 4 * 89, C_BUILTIN + 4 * 90);
        let call = |f: u32, args: &dyn Fn(&mut Mk) -> Vec<u32>| {
            let mut m = Mk::new(8, &[], &[]);
            let mut k = vec![f];
            k.extend(args(&mut m));
            let n = k.len() - 1;
            let mut bc = Vec::new();
            for i in 0..k.len() {
                bc.extend([op::LOAD_CONST, i as u8, 0]);
            }
            bc.extend([op::CALL, n as u8, op::RETURN]);
            m.consts = k;
            m.bc = bc;
            run_crafted(&m)
        };
        let out = call(star, &|_| vec![int(5)]);
        assert!(out.contains("TypeError: <impstar>() takes a module"), "{out:?}");
        let bad = "TypeError: <imp>() takes a name, a tuple of names or None, and a mode 0-3";
        let out = call(imp, &|_| vec![int(5), C_NONE, int(0)]);
        assert!(out.contains(bad), "a name 5: {out:?}");
        let out = call(imp, &|m| { let x = m.str("x"); vec![x, int(5), int(2)] });
        assert!(out.contains(bad), "a fromlist 5: {out:?}");
        let out = call(imp, &|m| { let x = m.str("x"); vec![x, C_NONE, int(9)] });
        assert!(out.contains(bad), "a mode 9: {out:?}");
    }

    /// #69.1: the verifier's CO_SPARE is the ROM's, and the ROM's is the
    /// most any native spends past a frame's stack (its `.assert CO_SPARE
    /// >= n` lines): a native that starts spending a third cell moves both.
    #[test]
    fn the_verifiers_spare_is_what_the_vm_spends() {
        let img = crate::asm::assemble(crate::rom::SOURCE, 0xFC_0000, 0x4_0000, 0xFF).unwrap();
        assert_eq!(img.symbols["CO_SPARE"] as usize, CO_SPARE);
        let most = crate::rom::SOURCE.lines()
            .filter_map(|l| l.split(';').next().unwrap().trim().strip_prefix(".assert CO_SPARE >= "))
            .map(|r| r.split(|c: char| !c.is_ascii_digit()).next().unwrap().parse::<usize>().unwrap())
            .max();
        assert_eq!(most, Some(CO_SPARE), "the largest .assert CO_SPARE >= n");
    }

    #[test]
    fn a_transfer_back_that_doesnt_poll_is_rejected() {
        let all = crafted();
        let get = |n: &str| all.iter().find(|(k, _)| *k == n).unwrap().1.verify();
        assert!(get("END_FINALLY's stub behind it").unwrap_err().why.contains("at or before it"));
        assert!(get("a handler before its range's end").unwrap_err().why.contains("before its range's end"));
    }

    #[test]
    fn a_with_s_peaks_and_send_s_iterator_are_checked() {
        let all = crafted();
        let get = |n: &str| all.iter().find(|(k, _)| *k == n).unwrap().1.verify();
        assert!(get("BEFORE_WITH's peak in the spare").unwrap_err().why.contains("past CO_STACK - CO_SPARE"));
        assert_eq!(get("BEFORE_WITH's peak inside"), Ok(()));
        assert!(get("WITH_EXIT's peak in the spare").unwrap_err().why.contains("past CO_STACK - CO_SPARE"));
        assert_eq!(get("WITH_EXIT's peak inside"), Ok(()));
        assert!(get("SEND to an int").unwrap_err().why.contains("where a K::Iter must be"));
        assert_eq!(get("SEND to an iterator"), Ok(()));
    }

    /// `n` FINALLY 3s, each reached (a chain of POP_JUMP_IF_FALSEs) and
    /// jumping to one END_FINALLY; the sites from `bad` on have a stub
    /// whose LIST_APPEND's target is a value.
    fn sites(n: usize, bad: usize) -> Mk {
        let exit = 13 * n;
        let body = exit + 4;
        let good = body + 1;
        let worse = good + 5;
        let w = |v: usize| [v as u8, (v >> 8) as u8];
        let mut bc = Vec::new();
        for i in 0..n {
            let stub = if i < bad { good } else { worse };
            bc.extend([op::LOAD_CONST, 0, 0, op::POP_JUMP_IF_FALSE]);
            bc.extend(w(13 * (i + 1)));
            bc.extend([op::FINALLY, FW_JUMP]);
            bc.extend(w(stub));
            bc.push(op::JUMP);
            bc.extend(w(body));
        }
        bc.extend([op::LOAD_CONST, 0, 0, op::RETURN]);
        bc.push(op::END_FINALLY);
        bc.extend([op::POP_TOP, op::LOAD_CONST, 0, 0, op::RETURN]);
        bc.extend([op::LOAD_CONST, 0, 0, op::LIST_APPEND, 0, op::RETURN]);
        Mk::new(5, &[C_NONE], &bc)
    }

    /// TSF_VERIFY (a test's switch): every compile goes through the ROM's
    /// verifier, and what the compiler makes passes it.
    #[test]
    fn tsf_verify_runs_the_rom_verifier_on_each_compile() {
        use crate::cpu::Bus;
        let img = crate::asm::assemble(crate::rom::SOURCE, 0xFC_0000, 0x4_0000, 0xFF).unwrap();
        let runs = 0x04_0000 + img.symbols["tv_runs"];
        let mut r = crate::threadsnake::Repl::boot().unwrap();
        let rd16 = |r: &mut crate::threadsnake::Repl| r.m.sys.read(runs) as u16 | (r.m.sys.read(runs + 1) as u16) << 8;
        let before = rd16(&mut r);
        r.verify_compiles();
        let out = r.exec("print([i * 2 for i in range(3)], (lambda x: x + 1)(2))", 300).unwrap();
        assert!(out.text.contains("[0, 2, 4] 3"), "{:?}", out.text);
        assert!(!out.text.contains("bad bytecode"), "{:?}", out.text);
        let after = rd16(&mut r);
        assert!(after > before, "the verifier ran: {before} -> {after}");
        // and without the switch, it doesn't
        let mut q = crate::threadsnake::Repl::boot().unwrap();
        let b = rd16(&mut q);
        q.exec("print(1)", 300).unwrap();
        assert_eq!(rd16(&mut q), b);
    }

    #[test]
    fn many_finally_sites_reach_their_stubs() {
        assert_eq!(sites(20, 20).verify(), Ok(()));
        assert!(sites(20, 16).verify().unwrap_err().why.contains("a Val where a K::List must be"));
        assert!(sites(24, 24).verify().unwrap_err().why.contains("more than 23"));
    }

    #[test]
    fn a_plain_module_passes() {
        // print(None)-ish: LOAD_CONST None; RETURN
        assert_eq!(Mk::new(3, &[C_NONE], &[op::LOAD_CONST, 0, 0, op::RETURN]).verify(), Ok(()));
    }

    /// The verifier's #54: a forged finally record. END_FINALLY takes only
    /// FINALLY's record, never three values that look like one (here a
    /// stub of 30000: a jump anywhere).
    #[test]
    fn end_finally_on_values_is_rejected() {
        let m = Mk::new(5, &[C_NONE, int(30000)], &[op::LOAD_CONST, 0, 0, op::LOAD_CONST, 0, 0, op::LOAD_CONST, 1, 0, op::END_FINALLY, op::LOAD_CONST, 0, 0, op::RETURN]);
        let e = m.verify().unwrap_err();
        assert!(e.why.contains("END_FINALLY on a Val"), "{e:?}");
        assert_eq!(e.pc, 9);
    }

    /// #56: LIST_APPEND reaches its list without a check; on a str it must
    /// be refused.
    #[test]
    fn list_append_on_a_str_is_rejected() {
        let mut m = Mk::new(4, &[], &[]);
        let s = m.str("abc");
        m.consts = vec![s, C_NONE];
        m.bc = vec![op::LOAD_CONST, 0, 0, op::LOAD_CONST, 1, 0, op::LIST_APPEND, 0, op::RETURN];
        let e = m.verify().unwrap_err();
        assert!(e.why.contains("a Str where a K::List must be"), "{e:?}");
        // and on a list it passes
        m.bc = vec![op::BUILD_LIST, 0, 0, op::LOAD_CONST, 1, 0, op::LIST_APPEND, 0, op::RETURN];
        assert_eq!(m.verify(), Ok(()));
    }

    /// The frame's stack is CO_STACK cells (and CO_SPARE): a code that goes
    /// deeper is refused.
    #[test]
    fn a_stack_past_co_stack_is_rejected() {
        let m = Mk::new(3, &[C_NONE], &[op::LOAD_CONST, 0, 0, op::LOAD_CONST, 0, 0, op::POP_TOP, op::RETURN]);
        let e = m.verify().unwrap_err();
        assert!(e.why.contains("past CO_STACK - CO_SPARE = 1"), "{e:?}");
        let mut ok = m.clone();
        ok.stack = 4;
        assert_eq!(ok.verify(), Ok(()));
    }

    /// #63: a raise where the stack is under a handler's depth (an except
    /// clause's cleanup over a cell already popped) is refused.
    #[test]
    fn a_raise_under_a_handlers_depth_is_rejected() {
        // [None] in a try of depth 1 whose handler is a cleanup:
        // POP_TOP, then a STORE_GLOBAL-free raise: CALL of None (raises)
        let m = Mk {
            extab: vec![[0, 9, 9, 1 | 2 << 8, 0xFFFF]],
            ..Mk::new(4, &[C_NONE], &[op::LOAD_CONST, 0, 0, op::POP_TOP, op::LOAD_CONST, 0, 0, op::CALL, 0, op::POP_EXCEPT, 1, op::RERAISE])
        };
        let e = m.verify().unwrap_err();
        assert!(e.why.contains("under the handler's depth 1"), "{e:?}");
    }
}
