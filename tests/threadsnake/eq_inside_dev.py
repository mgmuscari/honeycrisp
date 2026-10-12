# == between instances met inside a container (a tuple's items, list.index,
# x in a list) needs the class's __eq__ run from native code: until U12
# routes it through bytecode, an instance whose class has __eq__ there is
# the SystemError, loud rather than a wrong answer (#40.1; a pinned
# deviation for now). CPython calls __eq__.
# iigs: loud loud loud
class E:
    def __eq__(self, o):
        return 'yes'
e, e2 = E(), E()
out = []
for f in [lambda: (e,) == (e2,), lambda: [1, e2].index(e), lambda: e in [1, e2]]:
    try:
        out.append(f())
    except SystemError:
        out.append('loud')
print(*out)
