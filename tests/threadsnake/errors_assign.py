# Assigning to something that is not a name: CPython's message names what
# it is ("literal", "function call", ...) and suggests ==; Threadsnake's
# does not.
# iigs: SyntaxError: cannot assign to expression
5 = x
