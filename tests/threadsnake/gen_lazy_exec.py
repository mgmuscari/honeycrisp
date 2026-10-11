# The generator helpers are compiled the first time one is needed, also
# from inside exec() and eval() (mailbox #78, #81).
exec("print(list(x for x in range(3)))")
print(eval("sum(x * x for x in range(4))"), eval("list(map(abs, [-1, -2]))"))
print(list(enumerate("ab")), list(enumerate((c for c in "ab"), 5)))
print(list(zip((x for x in [1, 2]), "ab", strict=True)))
