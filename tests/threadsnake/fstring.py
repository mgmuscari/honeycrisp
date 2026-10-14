# f-strings (T5 U4): compiled to CONVERT, FORMAT and BUILD_STRING.
x = 42
s = 'ab'
print(f'x={x} s={s}')
print(f'{x}', f"{s}", F'{x}{s}', f'', f'plain')
print(f'{x=}', f'{ x = }', f'{x=:>5}', f'{s=}', f'{s=!s}', f'{x = !r:^6}|')
print(f'{s!r} {s!s} {s!a} {x!r:>6}|')
print(f'[{x:5}] [{x:<5}] [{x:^6}] [{x:*>7,}] [{x:#x}] [{x:08b}]')
w, f = 6, '*'
print(f'[{s:{w}}] [{s:{f}^{w}}] [{x:{f}>{w}d}] [{x:{"+" if x else ""}}]')
print(f'{{}} {{{x}}} }}{{')
d = {'k': 'v', 'n': [1, 2]}
print(f'{d["k"]} {d['n'][1]} {d}')
print(f'{x + 1} {x * 2:>4} {-x} {x if x > 40 else 0} {[i for i in range(3)]}')
print(f'{1, 2}', f'{(lambda y: y + 1)(x)}')
print('a' f'{x}' "b" f'{s}' 'c')
print(f'{f"{x}"}', f'{f"{s:>{w}}"}|')
print(f'{True} {None} {[1, "a"]} {(1,)} {range(2)} {ValueError("e")}')
def g(v=f'{x}!'):
    return v
print(g(), g(f'{s}?'))
def outer():
    y = 7
    def inner():
        return f'{y}-{x}'
    return inner()
print(outer())
print([f'{i:02}' for i in range(3)])
class C:
    k = 3
    t = f'{k}'
print(C.t)
n = 0
for i in range(3):
    n += len(f'{i}{i}')
print(n)
print(f'{"tab\tnl"!r}', f'\x41\n{x}'.split())
print(ascii('a'), ascii([1, 'b']), ascii(None))
try:
    ascii()
except TypeError as e:
    print('TypeError:', e)
