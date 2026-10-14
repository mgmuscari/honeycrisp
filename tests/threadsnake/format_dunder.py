# Instances in formatting (T5 U5): __format__, __str__, __repr__ from %,
# str.format, f-strings, format() and ascii(); path 1 at an op or a call,
# path 2 (the prelude) inside the native loops.
class P:
    def __str__(self):
        return 'S'
    def __repr__(self):
        return 'R'
    def __rmod__(self, o):
        return 'rmod'
class F:
    def __init__(self, v):
        self.v = v
    def __format__(self, spec):
        return '<' + spec + ':' + str(self.v) + '>'
class G:
    def __getitem__(self, k):
        return k * 2
class E:
    pass
class Q:
    def __repr__(self):
        return 'P\xe9'
class Pt:
    def __init__(self):
        self.x = 3
        self.items = [10, 20]
    @property
    def p(self):
        return 'prop'
p, f, q = P(), F(7), Q()
print('%s %r %a' % (p, p, p))
print('%s' % p, '%5s|%-5r|' % (p, p))
print('abc' % G(), '%s' % [p, 1], '%(a)s %(b)r' % {'a': p, 'b': p})
print('{} {!r} {!s} {!a} {:>6} {:x}'.format(p, p, p, p, f, f))
print('{0} {0!r} {1[1]} {k}'.format(p, [p, f], k=f))
t = Pt()
print('{0.x} {0.items[1]} {0.p} {t.x}'.format(t, t=t))
print(f'{p} {p!r} {p!a} {f} {f:spec} {p!r:>12}|')
w = 9
print(f'{f:{w}}', f'{[p]}', f'{[p]!r}', f'{(p,)}')
print(format(f), format(f, '^5'), format(p), format([p]), format(P(), ''))
print(ascii(p), ascii(q), ascii([q]), f'{q!a}', '%a' % (q,))
print(str(p), repr([p, p]), str(E())[:10], format(E())[:10], f'{E()}'[:10])
print(object.__format__(p, ''), object.__format__(5, ''))
class Sub(F):
    def __format__(self, spec):
        return 'sub' + super().__format__(spec)
print(f'{Sub(1):x}', '{:y}'.format(Sub(2)))
class K(Exception):
    pass
print(f'{K("e")}', '{!r}'.format(ValueError('v')), '%s' % (KeyError('k'),))
def deep(n):
    return f'{n}' if n == 0 else f'[{deep(n - 1)}]'
print(deep(5))
