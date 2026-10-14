# The dispatch table's NOPL lines for truth (U12): native code taking the
# truth of an instance whose class has __bool__ or __len__ needs a frame
# it can't restart into, so it is SystemError, loud rather than a wrong
# answer. A keyword argument's truth (zip's strict=, splitlines'
# keepends; a sort's reverse= runs in bytecode since U13), and a dunder's
# answer taken as a truth: __contains__'s, __eq__'s for a != made from
# it, and __exit__'s for an exception in a with (U16). CPython calls
# __bool__.
# iigs: loud loud loud loud
# iigs: loud
class B:
    def __bool__(s): return True
class C:
    def __contains__(s, x): return B()
class E:
    def __eq__(s, o): return B()
def t(f):
    try:
        f()
        return 'ran'
    except SystemError:
        return 'loud'
print(t(lambda: list(zip([1], [2], strict=B()))), t(lambda: 'a\nb'.splitlines(B())),
      t(lambda: 1 in C()), t(lambda: E() != E()))
class W:
    def __enter__(s):
        return s
    def __exit__(s, *a):
        return B()
def w():
    with W():
        raise KeyError('k')
print(t(w))
