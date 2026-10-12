# The dispatch table's NOPL lines for truth (U12): native code taking the
# truth of an instance whose class has __bool__ or __len__ needs a frame
# it can't restart into, so it is SystemError, loud rather than a wrong
# answer. A keyword argument's truth (sorted's and list.sort's reverse=,
# zip's strict=, splitlines' keepends), and a dunder's answer taken as a
# truth: __contains__'s, and __eq__'s for a != made from it. CPython calls
# __bool__.
# iigs: loud loud loud loud loud loud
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
print(t(lambda: sorted([2, 1], reverse=B())), t(lambda: [2, 1].sort(reverse=B())),
      t(lambda: list(zip([1], [2], strict=B()))), t(lambda: 'a\nb'.splitlines(B())),
      t(lambda: 1 in C()), t(lambda: E() != E()))
