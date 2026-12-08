; =====================================================================
; The seam between Threadsnake's two code banks (mailbox #22, #31).
;
; $FE holds the VM, the objects and everything that runs a program; $FD
; holds the lexer and the compiler, which run only to turn source into
; code objects. Each bank's code calls into the other only through the
; long veneers here (jsl/jml); a jsr, jmp, branch, absolute data operand
; or .word entry naming the other bank's label would land in its own bank
; instead (rom.rs threadsnake_never_names_another_banks_label_short).
;
; DBR is always the bank of the code running, so each bank's tables read
; with absolute addressing: a veneer into $FE sets DBR = $FE and puts the
; caller's back after; the one into $FD the same for $FD. The plb that
; restores DBR changes N and Z: across a veneer only C (and the
; registers) carry a result. ts_raise's messages are in $FE (the
; compiler's included); the pieces of an IndentationError the compiler
; prints from its own bank go through ts_puts_fd.
; =====================================================================

; ---- into $FE, for the compiler -----------------------------------------------

; Entry A16 I16; exit A16 I16; as the routine each calls.
        LONG ts_alloc_l, ts_alloc
        LONG tp_new_l, tp_new
        LONG ts_intern_l, ts_intern
        LONG md_modname_l, md_modname
        LONG mo_haskey_l, mo_haskey
        LONG ts_putdec_l, ts_putdec
        LONG ts_err_begin_l, ts_err_begin
        LONG ts_copy_l, ts_copy
        LONG nm_str_l, nm_str
; Fold an int operation for the compiler (compiler.s cp_fold): A = B_*
; (t0 op t1) or FO_NEG/FO_POS/FO_INV (op t0). r0 = the result, carry
; clear; or carry set when it would raise (a zero divisor, a negative
; shift or exponent, past 31 bits): ts_raise comes back here instead
; (fo_s), and the operation is left for run time, which raises as
; CPython does.
; Entry A16 I16; exit A16 I16. A, X, Y, t0-t3, m0-m_sign, err_a clobbered.
ts_fold_l:
        phb
        phk
        plb
        asl a
        tax
        tsc                     ; (ts_raise: S, then plb, rtl)
        sta f:fo_s
        jsr (fold_ops,x)
        lda #$0000
        sta f:fo_s
        plb
        clc
        rtl
fold_ops: .word int_add & $FFFF, int_sub & $FFFF, int_mul & $FFFF
        .word int_floordiv & $FFFF, int_mod & $FFFF
        .word 0, 0, 0, 0, 0, 0, 0, 0, 0, 0     ; (comparisons: never folded)
        .word int_pow & $FFFF, int_lshift & $FFFF, int_rshift & $FFFF
        .word int_and & $FFFF, int_xor & $FFFF, int_or & $FFFF
        .word ts_neg & $FFFF, ts_pos & $FFFF, ts_invert & $FFFF
        .assert * - fold_ops = (FO_INV+1) * 2, "a folded operation without a routine"
; Never return (ts_raise resets the stack, the long return with it; it
; and ts_repl set DBR themselves).
ts_raise_l:
        jmp ts_raise
; ts_raise for a message in $FC (#13: $FC's messages live there; their
; labels are ec_*, and the lint checks each is raised this way). Never
; returns.
ts_raise_fc_l:
        MX16
        lda #$00FC
        sta f:ts_mbank
        jmp ts_raise_m
; ts_raise for a message in $FD (T6a-0: $FD's messages live there, as
; ed_*; the lint checks each is raised this way). Never returns.
ts_raise_fd_l:
        MX16
        lda #$00FD
        sta f:ts_mbank
        jmp ts_raise_m
; ts_raise for a message in $FF (T6b U3b: iigs.s's live there, as ef_*;
; the lint checks each is raised this way). Never returns.
ts_raise_ff_l:
        MX16
        lda #$00FF
        sta f:ts_mbank
        jmp ts_raise_m
; ts_puts for a string in $FC (X), as ts_puts_fd for $FD's.
; Entry A16 I16; exit A16 I16. A, X clobbered.
ts_puts_fc:
        phb
        phk
        plb
@l:     lda $FC0000,x           ; (long, X: $FC's)
        and #$00FF
        beq @x
        phx
        jsr ts_putc
        plx
        inx
        bra @l
@x:     plb
        rtl
ts_err_end_l:
        phk
        plb
        jmp ts_err_end

; Print the zero-terminated string at $FD:X (the compiler's own text).
; Entry A16 I16; exit A16 I16. A, X, Y clobbered.
ts_puts_fd:
        phb
        phk
        plb
@l:     lda CP_BANK<<16,x       ; (long, X: the compiler's bank)
        and #$00FF
        beq @x
        phx
        jsr ts_putc
        plx
        inx
        bra @l
@x:     plb
        rtl

; ---- into $FE, for strings.s (bank $FC) ------------------------------------

; Entry A16 I16; exit A16 I16; as the routine each calls (but N and Z:
; only C and the registers carry a result across).
        LONG bi_int_l, bi_int
        LONG sl_indices_l, sl_indices   ; (bytearray.s, $FD: graphics U3)
        LONG cl_reverse_l, cl_reverse
        LONG int_tag_l, int_tag
        LONG int_untag0_l, int_untag0
        LONG kw_get_l, kw_get
        LONG kw_only_l, kw_only
        LONG ls_append_l, ls_append
        LONG ls_extend_l, ls_extend
        LONG ls_new_l, ls_new
        LONG mt_none_l, mt_none
        LONG mt_one_l, mt_one
        LONG mt_range_l, mt_range
        LONG sq_cells_l, sq_cells
        LONG ts_brepr_l, ts_brepr
        LONG str_new_l, str_new
        LONG py_undrive_l, py_undrive
        LONG str_put_l, str_put
        LONG ts_iter_m_l, ts_iter_m
        LONG ts_type_l, ts_type
        LONG umul32_l, umul32
        LONG vm_poll_l, vm_poll
        LONG vm_poll_io_l, vm_poll_io   ; (a disk read's yield: track.s, prodos.s, U10)
; ---- into $FE, for iters_fc.s (bank $FC, T3-0) ---------------------------------

; Entry A16 I16; exit A16 I16; as the routine each calls (N and Z don't
; carry across).
        LONG bi_arg0_l, bi_arg0
        LONG bi_atmost_l, bi_atmost
        LONG bi_key_l, bi_key
        LONG bi_nargs_l, bi_nargs
        LONG gl_load_l, gl_load         ; (T6a U2: modules.s)
        LONG md_flag_l, md_flag
        LONG md_new_l, md_new
        LONG bi_one_l, bi_one
        LONG bi_repr_l, bi_repr
        LONG bi_str_l, bi_str
        LONG bi_tail_l, bi_tail
        LONG ds_put_back_l, ds_put_back
        LONG hd_next_l, hd_next
        LONG int_untag1_l, int_untag1
        LONG is_same_l, is_same
        LONG it_hold_l, it_hold
        LONG it_new_l, it_new
        LONG ms_a_item_l, ms_a_item
        LONG ms_copy_l, ms_copy
        LONG ms_rev_a_l, ms_rev_a
        LONG ms_sort_l, ms_sort
        LONG ret_none_l, ret_none
        LONG rg_len_l, rg_len
        LONG rs_clear_l, rs_clear
        LONG rs_set_l, rs_set
        LONG srt_kw_l, srt_kw
        LONG srt_list_l, srt_list
        LONG srt_tail_l, srt_tail
        LONG st_newest_l, st_newest
        LONG ts_binary_l, ts_binary
        LONG ts_cmp_l, ts_cmp
        LONG ts_iter_l, ts_iter
        LONG vw_kind_l, vw_kind
; ---- into $FE, for exc.s (bank $FC, T3) ------------------------------------------

; Entry A16 I16; exit A16 I16; as the routine each calls.
        LONG ts_print_value_l, ts_print_value
        LONG ts_print_repr_l, ts_print_repr
        LONG ts_putc_l, ts_putc
        LONG ts_puts_l, ts_puts
        LONG ex_hidden_l, ex_hidden
        LONG ts_clear_native_l, ts_clear_native
; ---- into $FE, for pause.s (bank $FC, P6) -----------------------------------------

; Entry A16 I16; exit A16 I16; as the routine each calls.
        LONG gen_into_l, gen_into
        LONG vm_push_r0_l, vm_push_r0
        LONG vm_vbl_l, vm_vbl
        LONG py_endsess_l, py_endsess
        LONG vm_discard_l, vm_discard
        LONG ts_putname_l, ts_putname
        LONG str_cstr_l, str_cstr
        LONG ts_str_cap_l, ts_str_cap
        LONG ts_str_l, ts_str           ; (format.s, exc.s: T5)
        LONG int_dec_l, int_dec
        LONG dict_get_l, dict_get
        LONG ts_subscr_l, ts_subscr
        LONG str_concat_l, str_concat   ; (fstrings.s: U5b)
        LONG py_agent_code_l, py_agent_code
        LONG ht_contains_l, ht_contains     ; (classes.s)
        LONG dict_set_l, dict_set
        LONG ht_del_l, ht_del
        LONG ht_cands_l, ht_cands     ; (dunders.s <ht>, U14)
        LONG ts_thash_l, ts_thash
        LONG ht_add_h_l, ht_add_h
        LONG ht_del_h_l, ht_del_h
        LONG hs_room_l, hs_room
        LONG fn_qual_l, fn_qual
        LONG ts_typename_l, ts_typename
        LONG ht_new_l, ht_new
        LONG mt_data_l, mt_data
        THUNK bxv_mkclass, bi_mkclass_l
        THUNK bxv_object, bi_object_l
        THUNK bxv_issubclass, bi_issubclass_l
        THUNK bxv_getattr, bi_getattr_l
        THUNK bxv_hasattr, bi_hasattr_l
        THUNK bxv_setattr, bi_setattr_l
        THUNK bxv_delattr, bi_delattr_l
        THUNK bxv_super, bi_super_l
        THUNK bxv_objinit, bi_objinit_l
        THUNK bxv_staticm, bi_staticm_l
        THUNK bxv_classm, bi_classm_l
        THUNK bxv_property, bi_property_l
        THUNK bxv_pgetter, bi_pgetter_l
        THUNK bxv_psetter, bi_psetter_l
        THUNK bxv_pdeleter, bi_pdeleter_l
        THUNK bxv_vars, bi_vars_l
        THUNK bxv_objeq, bi_objeq_l
        THUNK bxv_objne, bi_objne_l
        THUNK bxv_objrepr, bi_objrepr_l
        THUNK bxv_objstr, bi_objstr_l
        THUNK bxv_rset, bi_rset_l
        THUNK bxv_callable, bi_callable_l
        THUNK bxv_ht, bi_ht_l
        THUNK bxv_objhash, bi_objhash_l
        THUNK bxv_excinit, bi_excinit_l
        THUNK bxv_excstr, bi_excstr_l
        THUNK bxv_keystr, bi_keystr_l
        THUNK bxv_format, bi_format_l
        THUNK bxv_ascii, bi_ascii_l
        THUNK bxv_objfmt, bi_objfmt_l
        THUNK bxv_asc, bi_asc_l
        THUNK bxv_pmm, bi_pmm_l
        THUNK bxv_fsplit, bi_fsplit_l
        THUNK bxv_dir, bi_dir_l         ; (pause.s: the agent's helpers)
        THUNK bxv_help, bi_help_l
        THUNK bxv_locals, bi_locals_l
        THUNK bxv_sig, bi_sig_l
        LONG ts_typecell_l, ts_typecell
        LONG mt_find_l, mt_find
        LONG ts_setattr_l, ts_setattr
        LONG ts_delattr_l, ts_delattr
        LONG ty_is_type_l, ty_is_type
        LONG ty_putname_l, ty_putname
        LONG ty_pname_l, ty_pname
        LONG gn_load_l, gn_load
        LONG dm_copy_l, dm_copy
; ts_truth's answer is Z: A = 0 and Z set when false, A = 1 when true.
ts_truth_l:
        phb
        phk
        plb
        jsr ts_truth
        beq @f
        plb
        lda #$0001
        rtl
@f:     plb
        lda #$0000
        rtl

; mt_tab's entries for the str methods in $FC (a dispatch table and its
; targets live in one bank): each a thunk to its long entry there.
; Entry A16 I16; exit A16 I16; as the method.
        THUNK sxv_rsplit, sx_rsplit_l
        THUNK sxv_split, sx_split_l
        THUNK sxv_join, sx_join_l
        THUNK sxv_strip, sx_strip_l
        THUNK sxv_lstrip, sx_lstrip_l
        THUNK sxv_rstrip, sx_rstrip_l
        THUNK sxv_startswith, sx_startswith_l
        THUNK sxv_endswith, sx_endswith_l
        THUNK sxv_find, sx_find_l
        THUNK sxv_rfind, sx_rfind_l
        THUNK sxv_rindex, sx_rindex_l
        THUNK sxv_index, sx_index_l
        THUNK sxv_count, sx_count_l
        THUNK sxv_replace, sx_replace_l
        THUNK sxv_upper, sx_upper_l
        THUNK sxv_lower, sx_lower_l
        THUNK sxv_isdigit, sx_isdigit_l
        THUNK sxv_isalpha, sx_isalpha_l
        THUNK sxv_isspace, sx_isspace_l
        THUNK sxv_isalnum, sx_isalnum_l
        THUNK sxv_isupper, sx_isupper_l
        THUNK sxv_islower, sx_islower_l
        THUNK sxv_splitlines, sx_splitlines_l
        THUNK sxv_partition, sx_partition_l
        THUNK sxv_rpartition, sx_rpartition_l
        THUNK sxv_zfill, sx_zfill_l
        THUNK sxv_ljust, sx_ljust_l
        THUNK sxv_rjust, sx_rjust_l
        THUNK sxv_center, sx_center_l
        THUNK sxv_capitalize, sx_capitalize_l
        THUNK sxv_title, sx_title_l
        THUNK sxv_format, sx_format_l   ; (format.s: T5 U3)

; bi_table's entries for pythia.s's builtins (in $FC): thunks to their
; long entries there. Entry A16 I16; exit A16 I16; as the builtin.
        THUNK bxv_exec, bi_exec_l
        THUNK bxv_eval, bi_eval_l
        THUNK bxv_compile, bi_compile_l
        THUNK bxv_pythia, bi_pythia_l
        THUNK bxv_py, bi_py_l
        THUNK bxv_breakpoint, bi_breakpoint_l

; bi_table's entries for iters_fc.s's builtins (in $FC): thunks to their
; long entries there. Entry A16 I16; exit A16 I16; as the builtin.
        THUNK bxv_sorted, bi_sorted_l
        THUNK bxv_reversed, bi_reversed_l
        THUNK bxv_enumerate, bi_enumerate_l
        THUNK bxv_zip, bi_zip_l
        THUNK bxv_min, bi_min_l
        THUNK bxv_max, bi_max_l
        THUNK bxv_sum, bi_sum_l
        THUNK bxv_any, bi_any_l
        THUNK bxv_all, bi_all_l
        THUNK bxv_keysort, bi_keysort_l
        THUNK bxv_mmempty, bi_mmempty_l
        THUNK bxv_prelude, bi_prelude_l
        THUNK bxv_detach, bi_detach_l

; mt_tab's entries for a generator's throw() and close() (in $FC, exc.s).
        THUNK gmv_throw, gm_throw_l
        THUNK gmv_close, gm_close_l

        .assert * <= $FF0000, "bank $FE runs into $FF"

; ---- bank $FC: strings.s, the str methods ------------------------------------

        .org $FC0000
        .ascii "PALIMPSEST homebrew IIgs ROM -- no Apple code inside"
        .byte 0
        .org $FC0100

; Long entries into $FC: each sets DBR = $FC and puts the caller's back.
; Entry A16 I16; exit A16 I16; as the routine each calls.
        LONG sx_rsplit_l, sx_rsplit
        LONG sx_split_l, sx_split
        LONG sx_join_l, sx_join
        LONG sx_strip_l, sx_strip
        LONG sx_lstrip_l, sx_lstrip
        LONG sx_rstrip_l, sx_rstrip
        LONG sx_startswith_l, sx_startswith
        LONG sx_endswith_l, sx_endswith
        LONG sx_find_l, sx_find
        LONG sx_rfind_l, sx_rfind
        LONG sx_rindex_l, sx_rindex
        LONG sx_index_l, sx_index
        LONG sx_count_l, sx_count
        LONG sx_replace_l, sx_replace
        LONG sx_upper_l, sx_upper
        LONG sx_lower_l, sx_lower
        LONG sx_isdigit_l, sx_isdigit
        LONG sx_isalpha_l, sx_isalpha
        LONG sx_isspace_l, sx_isspace
        LONG sx_isalnum_l, sx_isalnum
        LONG sx_isupper_l, sx_isupper
        LONG sx_islower_l, sx_islower
        LONG sx_splitlines_l, sx_splitlines
        LONG sx_partition_l, sx_partition
        LONG sx_rpartition_l, sx_rpartition
        LONG sx_zfill_l, sx_zfill
        LONG sx_ljust_l, sx_ljust
        LONG sx_rjust_l, sx_rjust
        LONG sx_center_l, sx_center
        LONG sx_capitalize_l, sx_capitalize
        LONG sx_title_l, sx_title
        LONG ss_isspace_l, ss_isspace
        LONG bi_exec_l, bi_exec
        LONG bi_eval_l, bi_eval
        LONG bi_compile_l, bi_compile
        LONG bi_pythia_l, bi_pythia
        LONG bi_py_l, bi_py
        LONG bi_breakpoint_l, bi_breakpoint
        LONG bi_sorted_l, bi_sorted
        LONG bi_reversed_l, bi_reversed
        LONG bi_enumerate_l, bi_enumerate
        LONG bi_zip_l, bi_zip
        LONG bi_min_l, bi_min
        LONG bi_max_l, bi_max
        LONG bi_sum_l, bi_sum
        LONG bi_any_l, bi_any
        LONG bi_all_l, bi_all
        LONG bi_keysort_l, bi_keysort
        LONG bi_mmempty_l, bi_mmempty
        LONG bi_prelude_l, bi_prelude
        LONG bi_detach_l, bi_detach
        LONG gm_throw_l, gm_throw
        LONG gm_close_l, gm_close
        LONG gen_raised_l, gen_raised
        LONG ex_make_l, ex_make
        LONG ex_print_line_l, ex_print_line
        LONG ex_pval_l, ex_pval
        LONG ex_prval_l, ex_prval
        LONG ex_getattr_l, ex_getattr
        LONG ex_isa_l, ex_isa
        LONG ex_cellattr_l, ex_cellattr
        LONG ex_boot_l, ex_boot
        LONG bi_excall_l, bi_excall
        LONG ex_inst_l, ex_inst
        LONG ex_match_l, ex_match
        LONG co_line_l, co_line
        LONG px_scan_l, px_scan
        LONG px_close_note_l, px_close_note
        LONG px_filter_l, px_filter
        LONG px_debug_l, px_debug
        LONG px_close_out_l, px_close_out
        LONG px_frame_in_l, px_frame_in
        LONG px_frame_out_l, px_frame_out
        LONG px_ki_once_l, px_ki_once
        LONG px_arrive_l, px_arrive
        LONG px_land_l, px_land
        LONG px_replaced_l, px_replaced
        LONG px_rearm_l, px_rearm
        LONG px_swallow_l, px_swallow
        LONG px_tok_end_l, px_tok_end
        LONG cl_load_name_l, cl_load_name   ; (classes.s)
        LONG cl_store_name_l, cl_store_name
        LONG cl_delete_name_l, cl_delete_name
        LONG cl_classderef_l, cl_classderef
        LONG cl_getattr_l, cl_getattr
        LONG cl_setattr_l, cl_setattr
        LONG cl_delattr_l, cl_delattr
        LONG bi_mkclass_l, bi_mkclass
        LONG cl_qualstr_l, cl_qualstr
        LONG cl_call_l, cl_call
        LONG dn_ret_l, dn_ret
        LONG cl_instattr_l, cl_instattr
        LONG cl_method_l, cl_method
        LONG cl_print_inst_l, cl_print_inst
        LONG cl_print_bound_l, cl_print_bound
        LONG cl_puttype_l, cl_puttype
        LONG bi_object_l, bi_object
        LONG cl_isa_l, cl_isa
        LONG bi_issubclass_l, bi_issubclass
        LONG bi_type3_l, bi_type3
        LONG bi_getattr_l, bi_getattr
        LONG bi_hasattr_l, bi_hasattr
        LONG bi_setattr_l, bi_setattr
        LONG bi_delattr_l, bi_delattr
        LONG bi_super_l, bi_super
        LONG bi_objinit_l, bi_objinit
        LONG cl_putmod_l, cl_putmod
        LONG dn_attrcall_l, dn_attrcall
        LONG dn_setcall_l, dn_setcall
        LONG bi_staticm_l, bi_staticm
        LONG bi_classm_l, bi_classm
        LONG bi_property_l, bi_property
        LONG bi_pgetter_l, bi_pgetter
        LONG bi_psetter_l, bi_psetter
        LONG bi_vars_l, bi_vars
        LONG dn_binop_l, dn_binop
        LONG dn_unary_l, dn_unary
        LONG dn_strof_l, dn_strof
        LONG bi_objeq_l, bi_objeq
        LONG bi_objne_l, bi_objne
        LONG bi_objrepr_l, bi_objrepr
        LONG bi_objstr_l, bi_objstr
        LONG bi_rset_l, bi_rset
        LONG bi_callable_l, bi_callable
        LONG bi_ht_l, bi_ht
        LONG bi_objhash_l, bi_objhash
        LONG bi_excinit_l, bi_excinit
        LONG bi_excstr_l, bi_excstr
        LONG bi_keystr_l, bi_keystr
        LONG fm_mod_l, fm_mod           ; (format.s: T5)
        LONG bi_format_l, bi_format
        LONG bi_ascii_l, bi_ascii
        LONG bi_objfmt_l, bi_objfmt
        LONG bi_asc_l, bi_asc
        LONG bi_pmm_l, bi_pmm
        LONG bi_fsplit_l, bi_fsplit
        LONG bi_dir_l, bi_dir
        LONG bi_help_l, bi_help
        LONG bi_locals_l, bi_locals
        LONG bi_sig_l, bi_sig
        LONG sx_format_l, sx_format
        LONG cl_bind_l, cl_bind         ; (methods.s mt_xattr: T5 U6)
        LONG fm_opconv_l, fm_opconv
        LONG fm_opfmt_l, fm_opfmt
        LONG fm_opbstr_l, fm_opbstr
        LONG dn_objattr_l, dn_objattr
        LONG dn_eqother_l, dn_eqother
        LONG dn_cmpother_l, dn_cmpother
        LONG dn_arother_l, dn_arother
        LONG dn_hashinst_l, dn_hashinst
        LONG bi_rs_l, bi_rs
        LONG bi_drain_l, bi_drain
        LONG dn_isiter_l, dn_isiter
        LONG dn_getiter_l, dn_getiter
        LONG dn_fornext_l, dn_fornext
        LONG dn_itercall_l, dn_itercall
        LONG dn_nextcall_l, dn_nextcall
        LONG dn_stopnext_l, dn_stopnext
        LONG dn_truth_l, dn_truth
        LONG dn_bwith_l, dn_bwith
        LONG dn_wexitcall_l, dn_wexitcall
        LONG dn_item_l, dn_item
        LONG dn_lencall_l, dn_lencall
        LONG dn_boolcall_l, dn_boolcall
        LONG dn_callinst_l, dn_callinst
        LONG dn_callfn_l, dn_callfn
        LONG bi_pdeleter_l, bi_pdeleter
