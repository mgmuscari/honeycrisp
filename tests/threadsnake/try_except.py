# T3 U2: try/except catches by class (the design's first RED test).
try:
    1 // 0
except ZeroDivisionError:
    print('caught')
try:
    x = 1 // 0
except ZeroDivisionError as e:
    print('as', e, repr(e), type(e).__name__, e.args)
try:
    e
except NameError as n:
    print('gone:', n)
def f(a):
    try:
        return 10 // a
    except ZeroDivisionError:
        return -1
print(f(2), f(0), f(5))
try:
    [][3]
except IndexError as e:
    print('index:', e)
try:
    {}['k']
except KeyError as e:
    print('key:', e, repr(e), e.args)
try:
    int('x1')
except ValueError as e:
    print('value:', e)
try:
    'a' + 1
except TypeError as e:
    print('type:', e)
try:
    undefined_name
except NameError as e:
    print('name:', e)
try:
    (5).nope
except AttributeError as e:
    print('attr:', e)
def g():
    print(v)
    v = 1
try:
    g()
except NameError as e:
    print('unbound, as NameError:', type(e).__name__, e)
try:
    next(iter([]))
except StopIteration as e:
    print('stop:', repr(e), e.value)
try:
    exec('x = (')
except SyntaxError as e:
    print('syntax:', type(e).__name__)
print('end')
