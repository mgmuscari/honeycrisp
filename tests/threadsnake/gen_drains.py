# list(), set(), sum(), min(), join and the other consumers that take all
# of an iterable take all of a generator's items first, then work on
# them; CPython works item by item, so an error part-way comes before the
# rest are made (here, before "three").
# iigs: one
# iigs: two
# iigs: three
# iigs: TypeError: unsupported operand type(s) for +: 'int' and 'str'
def g():
    print("one")
    yield 1
    print("two")
    yield "a"
    print("three")
    yield 3

print(sum(g()))
