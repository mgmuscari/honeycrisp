# str.format (T5 U3): automatic, numbered and keyword fields, attributes
# and indexes, conversions, nested specs, and {{ }}.
print('{} {} {}'.format(1, 'a', None))
print('{0} {1} {0}'.format('x', 'y'))
print('{a}-{b}'.format(a=1, b='two'))
print('{0} {a} {1}'.format(1, 2, a=3))
print('{{}} {{{0}}} }}{{'.format(5))
print('[{:>6}] [{:<6}] [{:^6}] [{:*^7}]'.format('ab', 'ab', 'ab', 'ab'))
print('[{:5d}] [{:+d}] [{:08,}] [{:#x}] [{:_b}]'.format(42, 42, 1234567, 255, 10))
print('{0!r} {0!s} {0!a} {1!r:>6}'.format('q', 'z'))
print('{!r}'.format([1, 'a']))
print('{0[1]} {1[0]!r}'.format(['a', 'b'], ('t',)))
print('{0[0][1]} {d[k]} {d[k2][0]}'.format([[1, 2]], d={'k': 'v', 'k2': 'w'}))
print('{0.real} {0.imag} {r.start} {r.stop}'.format(5, r=range(2, 9)))
print('{:{}}|{:{w}}|{:{f}{a}{w}}'.format(1, 4, 2, 3, w=5, f='*', a='^'))
print('{0:{1}}|'.format('x', 3))
print('{:{}{}}'.format(3, '>', 5))
print('{x}{y}{x}'.format(x='ab', y=''))
print(''.format(), 'plain'.format(1, 2, k=3))
print('{}'.format(True), '{:d}'.format(True), '{:>5}'.format(False))
print('{0}'.format((1, 2)), '{}'.format({'a': 1}), '{}'.format(range(3)))
print('{}'.format(ValueError('bad')), '{!r}'.format(KeyError('k')))
print('{:}'.format(7), '{0:}'.format('s'))
f = 'n={n:03d}'.format
print(f(n=7))
print('{0}{1}{2}{3}{4}{5}{6}{7}{8}{9}{10}'.format(*range(11)))
print('{:,}'.format(-1073741824), '{:_x}'.format(1073741823))
print(str.format('{}!', 'hi'), '{0}'.format(*[4, 5]), '{a}'.format(**{'a': 6}))
print('{0[-1]}'.format({'-1': 'neg'}))
m = 'x{}'.format
print(m(1), repr(str.format)[:23])
try:
    [].format
except AttributeError as e:
    print('AttributeError:', e)
