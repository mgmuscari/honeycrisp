# T3 U2: raise, raise ... from, bare raise; __context__ and __cause__.
def check(f):
    try:
        f()
    except BaseException as e:
        c = e.__context__
        print(type(e).__name__, e.args, type(c).__name__ if c is not None else None,
              repr(e.__cause__), e.__suppress_context__)
def r1():
    raise ValueError
def r2():
    raise ValueError('given', 2)
def r3():
    try:
        1 // 0
    except ZeroDivisionError as z:
        raise KeyError('k') from z
def r4():
    try:
        1 // 0
    except ZeroDivisionError:
        raise KeyError('k') from None
def r5():
    try:
        [][0]
    except IndexError:
        raise RuntimeError('during')
def r6():
    raise 5
def r7():
    raise ValueError from 3
def r8():
    raise
def r9():
    e = TypeError('kept')
    try:
        raise e
    except TypeError as t:
        print('same object', t is e)
        raise
def r10():
    raise KeyError(KeyError('x'))
for f in [r1, r2, r3, r4, r5, r6, r7, r8, r9, r10]:
    check(f)
try:
    raise StopIteration(7)
except StopIteration as s:
    print('value', s.value)
def r11():
    try:
        raise ValueError('a')
    except ValueError:
        pass
    raise
check(r11)
try:
    raise ValueError
except (TypeError, ValueError) as e:
    print('tuple', repr(e))
try:
    try:
        raise ValueError('x')
    except 5:
        print('no')
except TypeError as e:
    print('bad except:', e)
print('end')
