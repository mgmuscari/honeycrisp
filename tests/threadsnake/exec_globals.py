# exec() and eval() run in the session's globals until Threadsnake has
# modules (T6): a dict of globals is refused.
# iigs: TypeError: exec() and eval() run in the session's globals until Threadsnake's modules (T6)
exec("x = 1", {})
