# The spec mini-language's errors, CPython's words (T5 U2).
def t(v, s):
    try:
        print(repr(format(v, s)))
    except Exception as e:
        print(type(e).__name__ + ':', e)
for s in ('q', 's', '.2', '+.2', 'q.2', '5x5', 'x_', ',x', ',o', ',b', ',c', ',n', '_n', '_c', ',_', '_,', '__', ',,',
          '.', '.x', 'z', 'z5', '#c', '+c', ' c', '99999999999999999999', '\x01', '=', '.0', ',s'):
    t(5, s)
for s in ('d', 'q', '+', ' ', '-', '#', '=5', '0=5', ',', '_', '__', 'z', '5q5', '.', 'x', 'c', 'n', '+5'):
    t('a', s)
for s in ('s', 'x5'):
    t(True, s)
t(-1, 'c')
t(1114112, 'c')
t(None, '5')
t(None, 's')
t([1], 'x')
t({1: 2}, '>9')
t(ValueError('x'), 's')
t(int, 's')
for args in ((), (1, '', 3)):
    try:
        format(*args)
    except TypeError as e:
        print('TypeError:', e)
for a in (2, None, [1]):
    try:
        format(1, a)
    except TypeError as e:
        print('TypeError:', e)
try:
    format(1, spec='')
except TypeError as e:
    print('TypeError:', e)
