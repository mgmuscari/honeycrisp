# T4 U9b (#44): the verifier's u9r repros and print/str through CALL_EX.
# 1: print(*...) and str(*...) redirected through CALL_EX (with **k)
class A:
    def __init__(self, n): self.n = n
    def __repr__(self): return 'A' + str(self.n)
    def __str__(self): return 'a' + str(self.n)
args = [A(1), A(2)]
print(*[A(0)], sep='-')
print(*args, sep='-')
print(*args, **{'sep': '-', 'end': '!\n'})
print('x', *args, 'y', **{'sep': '|'})
print(str(*[A(3)]), repr(*[A(4)]))
print(str(*[[A(5)]]))
kw = {'sep': '+'}
print(*[[A(6)], (A(7),)], **kw)
def f(*a, **k):
    return str(*a, **k)
print(f(A(8)))
# 2: __str__ without __repr__: repr() is object's, never __str__
class S2:
    def __str__(self): return 'S!'
print(repr(S2())[:12], str([S2()])[:10], str(S2()), [str(S2())])
# 3: a declined == with the instance on either side
class E3:
    def __eq__(self, o):
        return NotImplemented
e3 = E3()
print(e3 == 1, 1 == e3, e3 != 1, 1 != e3)
class E4:
    def __eq__(self, o): return 'yes'
print(1 == E4(), E4() == 1)
# 4: a repr recursing through an instance: [...] across frames
class Rec:
    def __init__(self): self.me = [self]
    def __repr__(self): return 'Rec' + repr(self.me)
print(repr(Rec()), [Rec()])
class R5:
    def __repr__(self): return 'R'
l5 = [R5()]
l5.append(l5)
print(l5, str(l5))
# 5: object's own dunders through a class without them, and an instance
class P6: pass
p6 = P6()
print(object.__ne__(p6, p6), p6.__eq__(p6), p6.__ne__(p6), P6.__eq__(p6, 1), type(p6).__ne__(p6, 1), hasattr(p6, '__eq__'))
