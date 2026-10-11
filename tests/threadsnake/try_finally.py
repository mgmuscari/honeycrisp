# T3 U2: finally runs on every exit: normally, on a raise, on return,
# break and continue; a finally's own return or raise wins.
log = []
def f(n):
    try:
        if n == 0:
            return 'zero'
        if n == 1:
            1 // 0
        log.append('body')
    finally:
        log.append('finally')
    return 'end'
print(f(0), log)
try:
    f(1)
except ZeroDivisionError:
    print('raised through', log)
print(f(2), log)
def g():
    for i in range(5):
        try:
            if i == 1:
                continue
            if i == 3:
                break
            print('g body', i)
        finally:
            print('g finally', i)
    return i
print(g())
def h():
    try:
        return 1
    finally:
        return 2
print(h())
def k():
    try:
        1 // 0
    finally:
        return 'swallowed'
print(k())
def m():
    try:
        try:
            return 'inner'
        finally:
            print('inner finally')
    finally:
        print('outer finally')
print(m())
def p():
    try:
        try:
            raise KeyError('a')
        finally:
            print('p inner finally')
    except KeyError as e:
        print('p caught', e)
        return 'p'
    finally:
        print('p outer finally')
print(p())
def q():
    try:
        raise ValueError('first')
    finally:
        raise TypeError('second')
try:
    q()
except TypeError as e:
    print('second wins', e, repr(e.__context__))
def r():
    while True:
        try:
            try:
                break
            finally:
                print('r inner')
        finally:
            print('r outer')
    return 'r done'
print(r())
def s(items):
    out = []
    for x in items:
        try:
            try:
                if x < 0:
                    raise ValueError(x)
                out.append(10 // x)
            except ZeroDivisionError:
                out.append('div')
                continue
            finally:
                out.append('f')
        except ValueError as e:
            out.append('neg')
    return out
print(s([1, 0, -1, 5]))
def t():
    try:
        pass
    finally:
        print('t finally')
    try:
        return 't'
    except Exception:
        return 'no'
print(t())
