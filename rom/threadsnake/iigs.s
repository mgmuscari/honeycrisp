; =====================================================================
; The iigs module (T6b): the machine's own calls, flat functions in
; Applesoft's spirit. Bank $FF below $C100, after prodos.s; its routines
; run with DBR = $FF, entered from $FE's half (modules.s bi_text and
; the rest, which check the arguments) through the LONG veneers here.
;
; Each native is a builtin named <text> (defs.s IG_N, objects.s ig_names), which no
; program can spell; the module's source binds each under its public
; name, so iigs.text is the builtin itself (no Python frame) and text
; alone is a NameError in __main__.
; =====================================================================

        LONG ig_text_l, ig_text

; The module's source (prodos.s bm_tab entry 3), compiled as the driver's
; is: its <names> are names.
bm_iigs:
        .byte "text = <text>",10
        .byte 0

; text(): nothing yet (U2 turns SHR off).
; Entry A16 I16; exit A16 I16.
ig_text:
        rts

        .assert * <= $FFC100, "iigs.s runs into the slots' firmware space ($FF:C100, #3)"
