# == between instances met inside a container (a tuple's items, list.index,
# x in a list) runs the class's __eq__: U12 sends that work through
# bytecode (it was a pinned SystemError until then, #40.1).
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
