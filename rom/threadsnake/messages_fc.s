; =====================================================================
; Messages in bank $FC (T4 U6b, the bank move: #13, #26): the error
; messages $FE's code raises only by `ldx #ec_x & $FFFF` and then
; `jmp ts_raise_fc` ($FE) or `jml ts_raise_fc_l` ($FC, $FD), which read
; them here (repl.s ts_raise_m; the lint checks each one's reader). Grouped
; by the file that raises them. Messages that are passed around, kept in
; tables or compared (e_keyerror) stay in $FE.
; =====================================================================

; ---- repl.s
ec_exkw: .byte "TypeError: ",1,"() takes no keyword arguments",0
ec_impkw: .byte "TypeError: ImportError() got an unexpected keyword argument '",1,"'",0
ec_memory: .byte "MemoryError",0
ec_locals: .byte "SyntaxError: a function has more than 255 local variables (Threadsnake's limit)",0
ec_freevars: .byte "SyntaxError: a function uses more than 127 free variables (Threadsnake's limit)",0
ec_cellvars: .byte "SyntaxError: a function has more than 127 variables its inner functions use (Threadsnake's limit)",0
ec_stackcells: .byte "SyntaxError: an expression needs more than 252 stack cells (Threadsnake's limit)",0
ec_nonlocal_mod: .byte "SyntaxError: nonlocal declaration not allowed at module level",0
ec_nonlocal_none: .byte "SyntaxError: no binding for nonlocal '",1,"' found",0
ec_nonlocal_param: .byte "SyntaxError: name '",1,"' is parameter and nonlocal",0
ec_nonlocal_global: .byte "SyntaxError: name '",1,"' is nonlocal and global",0
ec_nonlocal_before: .byte "SyntaxError: name '",1,"' is assigned to before nonlocal declaration",0
ec_star2: .byte "SyntaxError: multiple starred expressions in assignment",0
ec_targets: .byte "SyntaxError: too many chained assignment targets (more than 32)",0
ec_capcompile: .byte "SystemError: compiling during a capture",0
ec_fname: .byte "TypeError: expected str, bytes or os.PathLike object, not ",2,0
ec_nomodule: .byte "SystemError: compiling with no module (a defect)",0
ec_bound_m: .byte "SystemError: a try region next to a call (a compiler defect)",0
ec_nested: .byte "SyntaxError: too many statically nested blocks",0
ec_tryblock: .byte "SyntaxError: expected 'except' or 'finally' block",0
ec_baremust: .byte "SyntaxError: default 'except:' must be last",0
ec_held: .byte "SystemError: too many objects held",0
ec_longline: .byte "SyntaxError: line too long (more than 253 characters)",0
ec_interrupt: .byte "KeyboardInterrupt",0
ec_timeout: .byte "TimeoutError: the exec ran past 30 s and was stopped",0
ec_names: .byte "MemoryError: too many names",0
ec_namelong: .byte "MemoryError: name too long (more than 255 characters)",0
ec_toolong: .byte "MemoryError: the program is too big to compile",0
ec_overflow: .byte "OverflowError: integer out of range (31 bits)",0
ec_syntax: .byte "SyntaxError: invalid syntax",0
ec_assign: .byte "SyntaxError: cannot assign to expression",0
ec_unterminated: .byte "SyntaxError: unterminated string literal (detected at line ",5,")",0
ec_xescape: .byte "SyntaxError: (unicode error) truncated \\xXX escape",0
ec_zeros: .byte "SyntaxError: leading zeros in decimal integer literals are not permitted; use an 0o prefix for octal integers",0
ec_unclosed: .byte "SyntaxError: '(' was never closed",0
ec_unmatched: .byte "SyntaxError: unmatched ')'",0
ec_colon: .byte "SyntaxError: expected ':'",0
ec_parens: .byte "SyntaxError: too many nested parentheses",0
ec_execkind: .byte "TypeError: exec() and eval() run a module's code object, not a function's",0
ec_break: .byte "SyntaxError: 'break' outside loop",0
ec_continue: .byte "SyntaxError: 'continue' not properly in loop",0
ec_return: .byte "SyntaxError: 'return' outside function",0
ec_yieldout: .byte "SyntaxError: 'yield' outside function",0
ec_dupparam: .byte "SyntaxError: duplicate argument '",1,"' in function definition",0
ec_indent: .byte "IndentationError: unexpected indent",0
ec_dedent: .byte "IndentationError: unindent does not match any outer indentation level",0
ec_toodeep: .byte "IndentationError: too many levels of indentation",0
ec_taberr: .byte "TabError: inconsistent use of tabs and spaces in indentation",0
ec_compiler_depth: .byte "RecursionError: maximum recursion depth exceeded during compilation",0
ec_recursion: .byte "RecursionError: maximum recursion depth exceeded",0
ec_name: .byte "NameError: name '",1,"' is not defined",0
ec_freeunb: .byte "NameError: cannot access free variable '",1,"' where it is not associated with a value in enclosing scope",0
ec_unbound: .byte "UnboundLocalError: cannot access local variable '",1,"' where it is not associated with a value",0
ec_binop: .byte "TypeError: unsupported operand type(s) for ",4,": '",2,"' and '",3,"'",0
ec_compare: .byte "TypeError: '",4,"' not supported between instances of '",2,"' and '",3,"'",0
ec_invert: .byte "TypeError: bad operand type for unary ~: '",2,"'",0
ec_negshift: .byte "ValueError: negative shift count",0
ec_negpow: .byte "ValueError: a negative exponent needs floats, which Threadsnake does not have yet",0
ec_neg:  .byte "TypeError: bad operand type for unary -: '",2,"'",0
ec_pos:  .byte "TypeError: bad operand type for unary +: '",2,"'",0
ec_concat: .byte "TypeError: can only concatenate str (not ",34,3,34,") to str",0
ec_mulseq: .byte "TypeError: can't multiply sequence by non-int of type '",3,"'",0
ec_nolen: .byte "TypeError: object of type '",2,"' has no len()",0
ec_lenargs: .byte "TypeError: len() takes exactly one argument (",5," given)",0
ec_strargs: .byte "TypeError: str() takes at most 1 argument (",5," given)",0
ec_runargs: .byte "TypeError: run() takes from 0 to 1 positional arguments but ",5," were given",0
ec_runsrc: .byte "TypeError: run() argument must be str, not ",2,0
ec_runnul: .byte "SyntaxError: source code string cannot contain null bytes",0
ec_peekargs: .byte "TypeError: peek() takes from 1 to 2 arguments (",5," given)",0
ec_pokeargs: .byte "TypeError: poke() takes exactly 2 arguments (",5," given)",0
ec_address: .byte "ValueError: address must be in range(0, 0x1000000)",0
ec_byte: .byte "ValueError: byte must be in range(0, 256)",0
ec_notint: .byte "TypeError: '",2,"' object cannot be interpreted as an integer",0

; ---- calls.s
ec_execglobals: .byte "TypeError: exec() and eval() take no locals but their globals in Threadsnake",0
ec_execcode: .byte "TypeError: a code object runs in the module it was compiled in, in Threadsnake",0
ec_execglob: .byte "TypeError: exec() globals must be a dict, not ",2,0
ec_evalglob: .byte "TypeError: globals must be a dict",0
ec_evalglobm: .byte "TypeError: globals must be a real dict; try eval(expr, {}, mapping)",0
ec_execloc: .byte "TypeError: locals must be a mapping or None, not ",2,0
ec_evalloc: .byte "TypeError: locals must be a mapping",0
ec_compmodev: .byte "ValueError: compile() mode must be 'exec', 'eval' or 'single'",0
ec_pythiaargs: .byte "TypeError: pythia() takes no arguments (",5," given)",0
ec_pyop: .byte "SystemError: <py>: no such operation",0
ec_nocard: .byte "RuntimeError: no Pythia card in slot 4",0
ec_pydrv: .byte "RuntimeError: pythia() drives the session: not inside an agent's exec",0

; ---- gens.s
ec_genrunning: .byte "ValueError: generator already executing",0
ec_gensend: .byte "TypeError: can't send non-None value to a just-started generator",0
ec_genignored: .byte "RuntimeError: generator ignored GeneratorExit",0
ec_genstop: .byte "RuntimeError: generator raised StopIteration",0
ec_throwtype: .byte "TypeError: exceptions must be classes or instances deriving from BaseException, not ",2,0
ec_mapargs: .byte "TypeError: map() must have at least two arguments.",0
ec_filterargs: .byte "TypeError: filter expected 2 arguments, got ",5,0
ec_callit: .byte "TypeError: iter(v, w): v must be callable",0

; ---- builtins.s
ec_monexec: .byte "RuntimeError: monitor() needs the keyboard: not inside an agent's exec",0
ec_runexec: .byte "RuntimeError: run() ends the session: not inside an agent's exec",0
ec_typeargs: .byte "TypeError: type() takes 1 or 3 arguments",0
ec_notiter2: .byte "TypeError: '",2,"' object is not an iterator",0
ec_stop: .byte "StopIteration",0
ec_abs:  .byte "TypeError: bad operand type for abs(): '",2,"'",0
ec_isarg: .byte "TypeError: isinstance() arg 2 must be a type, a tuple of types, or a union",0
ec_isdepth: .byte "RecursionError: maximum recursion depth exceeded in __instancecheck__",0
ec_ordlen: .byte "TypeError: ord() expected a character, but string of length ",5," found",0
ec_ordtype: .byte "TypeError: ord() expected string of length 1, but ",2," found",0
ec_chr256: .byte "ValueError: chr() arg not in range(256)",0
ec_chrrange: .byte "ValueError: chr() arg not in range(0x110000)",0
ec_inttype: .byte "TypeError: int() argument must be a string, a bytes-like object or a real number, not '",2,"'",0
ec_intmissing: .byte "TypeError: int() missing string argument",0
ec_intbase: .byte "TypeError: int() can't convert non-string with explicit base",0
ec_intbadbase: .byte "ValueError: int() base must be >= 2 and <= 36, or 0",0

; ---- containers.s
ec_range0: .byte "TypeError: range expected at least 1 argument, got 0",0
ec_range4: .byte "TypeError: range expected at most 3 arguments, got ",5,0
ec_rangestep: .byte "ValueError: range() arg 3 must not be zero",0
ec_seqcat: .byte "TypeError: can only concatenate ",2," (not ",34,3,34,") to ",2,0
ec_notsub: .byte "TypeError: '",2,"' object is not subscriptable",0
ec_seqidx: .byte "TypeError: ",2," indices must be integers or slices, not ",3,0
ec_seqrange: .byte "IndexError: ",2," index out of range",0
ec_stridx: .byte "TypeError: string indices must be integers, not '",3,"'",0
ec_strrange: .byte "IndexError: string index out of range",0
ec_rangeidx: .byte "IndexError: range object index out of range",0
ec_reprdepth: .byte "RecursionError: maximum recursion depth exceeded while getting the repr of an object",0
ec_cmpdepth: .byte "RecursionError: maximum recursion depth exceeded in comparison",0
ec_listargs: .byte "TypeError: list expected at most 1 argument, got ",5,0
ec_tupleargs: .byte "TypeError: tuple expected at most 1 argument, got ",5,0
ec_innotiter: .byte "TypeError: argument of type '",3,"' is not iterable",0
ec_instr: .byte "TypeError: 'in <string>' requires string as left operand, not ",2,0
ec_setitem: .byte "TypeError: '",2,"' object does not support item assignment",0
ec_setrange: .byte "IndexError: list assignment index out of range",0
ec_unpackleast: .byte "ValueError: not enough values to unpack (expected at least ",5,", got ",6,")",0

; ---- slices.s
ec_slice0: .byte "TypeError: slice expected at least 1 argument, got 0",0
ec_slice4: .byte "TypeError: slice expected at most 3 arguments, got ",5,0
ec_sliceidx: .byte "TypeError: slice indices must be integers or None or have an __index__ method",0
ec_slicestep: .byte "ValueError: slice step cannot be zero",0
ec_slicesize: .byte "ValueError: attempt to assign sequence of size ",5," to extended slice of size ",6,0

; ---- hash.s
ec_unhashable: .byte "TypeError: unhashable type: '",2,"'",0
ec_hashdepth: .byte "RecursionError: maximum recursion depth exceeded",0
ec_builder: .byte "SystemError: a builder started inside another",0
ec_dictkeys: .byte "RuntimeError: dictionary keys changed during iteration",0
ec_dictlen: .byte "ValueError: dictionary update sequence element #",5," has length ",6,"; 2 is required",0
ec_dictargs: .byte "TypeError: dict expected at most 1 argument, got ",5,0
ec_hashargs: .byte "TypeError: hash() takes exactly one argument (",5," given)",0

; ---- methods.s
ec_noattr: .byte "AttributeError: '",2,"' object has no attribute '",1,"'",0
ec_notw: .byte "AttributeError: attribute '",1,"' of 'int' objects is not writable",0
ec_namestr: .byte "TypeError: __name__ must be set to a string object",0
ec_roattr: .byte "AttributeError: readonly attribute",0
ec_mro_m:  .byte "AttributeError: '",2,"' object attribute '",1,"' is read-only",0
ec_nodict_m: .byte "AttributeError: '",2,"' object has no attribute '",1,"' and no __dict__ for setting new attributes",0
ec_nokw: .byte "TypeError: ",1,"() takes no keyword arguments",0
ec_mnokw: .byte "TypeError: ",2,".",1,"() takes no keyword arguments",0
ec_kwunexp: .byte "TypeError: ",1,"() got an unexpected keyword argument '",8,"'",0
ec_mone: .byte "TypeError: ",2,".",1,"() takes exactly one argument (",5," given)",0
ec_mnone: .byte "TypeError: ",2,".",1,"() takes no arguments (",5," given)",0
ec_popempty: .byte "IndexError: pop from empty list",0
ec_popindex: .byte "IndexError: pop index out of range",0
ec_remove: .byte "ValueError: list.remove(x): x not in list",0
ec_rgindex: .byte "ValueError: ",7," is not in range",0
ec_idxint: .byte "TypeError: slice indices must be integers or have an __index__ method",0
ec_sortpos: .byte "TypeError: sort() takes no positional arguments",0
ec_sortkw: .byte "TypeError: sort() takes at most 2 keyword arguments (",5," given)",0
ec_mustnone: .byte "TypeError: must be str or None, not ",2,0
ec_substr: .byte "ValueError: substring not found",0
ec_emptysep: .byte "ValueError: empty separator",0
ec_splitargs: .byte "TypeError: ",1,"() takes at most 2 arguments (",5," given)",0
ec_slargs: .byte "TypeError: splitlines() takes at most 1 argument (",5," given)",0
ec_replace2: .byte "TypeError: replace() takes at least 2 positional arguments (",5," given)",0
ec_replace3: .byte "TypeError: replace() takes at most 3 arguments (",5," given)",0
ec_joinitem: .byte "TypeError: sequence item ",5,": expected str instance, ",3," found",0
ec_fill1: .byte "TypeError: The fill character must be exactly one character long",0
ec_fillchr: .byte "TypeError: The fill character must be a unicode character, not ",2,0

; ---- format.s (T5)
ec_fmtinc: .byte "ValueError: incomplete format",0
ec_fmtkey: .byte "ValueError: incomplete format key",0
ec_fmtnargs: .byte "TypeError: not enough arguments for format string",0
ec_fmtnotall: .byte "TypeError: not all arguments converted during string formatting",0
ec_fmtmap: .byte "TypeError: format requires a mapping",0
ec_fmtstar: .byte "TypeError: * wants int",0
ec_fmtchar: .byte "TypeError: %c requires int or char",0
ec_fmtcover: .byte "OverflowError: %c arg not in range(0x110000)",0
ec_fmtcrange: .byte "OverflowError: %c arg not in range(256)",0  ; (chr()'s: Strings are bytes)
ec_fmtboth: .byte "ValueError: Cannot specify both ',' and '_'.",0
ec_fmtnoprec: .byte "ValueError: Format specifier missing precision",0
ec_fmtdigits: .byte "ValueError: Too many decimal digits in format string",0
ec_fmtarg2n: .byte "TypeError: format() argument 2 must be str, not None",0
ec_fmtdeep: .byte "ValueError: Max string recursion exceeded",0
ec_fmtnoend: .byte "ValueError: expected '}' before end of string",0
ec_fmtbrace: .byte "ValueError: unexpected '{' in field name",0
ec_fmtconvend: .byte "ValueError: end of string while looking for conversion specifier",0
ec_fmtunm: .byte "ValueError: unmatched '{' in format spec",0
ec_fmtcolon: .byte "ValueError: expected ':' after conversion specifier",0
ec_fmtindex: .byte "IndexError: Replacement index ",5," out of range for positional args tuple",0
ec_fmtempty: .byte "ValueError: Empty attribute in format string",0
ec_fmtret: .byte "TypeError: __format__ must return a str, not ",2,0
ec_objfmtn: .byte "TypeError: object.__format__() takes exactly one argument (",5," given)",0
ec_objfmtarg: .byte "TypeError: __format__() argument must be str, not ",2,0
ec_fsingle: .byte "SyntaxError: f-string: single '}' is not allowed",0
ec_fexpect: .byte "SyntaxError: f-string: expecting '}'",0
ec_fmtfollow: .byte "ValueError: Only '.' or '[' may follow ']' in format field specifier",0

; ---- dicts.s
ec_popitem: .byte "KeyError: popitem(): dictionary is empty",0  ; (str(e): its repr)

; ---- sets.s
ec_setpop: .byte "KeyError: pop from an empty set",0  ; (str(e): its repr)

; ---- iters.s
ec_bione: .byte "TypeError: ",1,"() takes exactly one argument (",5," given)",0
ec_atmostn: .byte "TypeError: ",1,"() takes at most ",6," arguments (",5," given)",0
ec_notrev: .byte "TypeError: '",2,"' object is not reversible",0
ec_enumarg: .byte "TypeError: enumerate() missing required argument 'iterable'",0
ec_enumkw: .byte "TypeError: '",8,"' is an invalid keyword argument for enumerate()",0
ec_zipkw: .byte "TypeError: zip() takes at most 1 keyword argument (",5," given)",0
ec_mmkw: .byte "TypeError: ",1,"() takes at most 2 keyword arguments (",5," given)",0
ec_sortmod: .byte "ValueError: list modified during sort",0
ec_mmdefault: .byte "TypeError: Cannot specify a default for ",1,"() with multiple positional arguments",0
ec_mmempty: .byte "ValueError: ",1,"() iterable argument is empty",0
ec_sumargs: .byte "TypeError: sum() takes at least 1 positional argument (0 given)",0
ec_sumstr: .byte "TypeError: sum() can't sum strings [use ''.join(seq) instead]",0

; ---- unwind.s
ec_raisetype: .byte "TypeError: exceptions must derive from BaseException",0
ec_causetype: .byte "TypeError: exception causes must derive from BaseException",0
ec_noactive: .byte "RuntimeError: No active exception to reraise",0
ec_catchtype: .byte "TypeError: catching classes that do not inherit from BaseException is not allowed",0

        .assert * <= $FD0000, "bank $FC runs into $FD"
