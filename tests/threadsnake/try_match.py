# T3 U2: except clauses match by class, the hierarchy, tuples, in order;
# else runs when nothing raised; an unmatched raise goes on outward.
def t(f):
    try:
        f()
    except (KeyError, IndexError) as e:
        print('lookup', type(e).__name__, e)
    except ArithmeticError as e:
        print('arith', type(e).__name__)
    except Exception as e:
        print('other', type(e).__name__, e)
    else:
        print('fine')
t(lambda: [][1])
t(lambda: {}['x'])
t(lambda: 1 // 0)
t(lambda: 1 % 0)
t(lambda: int('q'))
t(lambda: 5)
t(lambda: None + 1)
def outer():
    try:
        try:
            [].pop()
        except KeyError:
            print('not here')
        print('not here either')
    except IndexError as e:
        print('outer caught', e)
    return 'done'
print(outer())
try:
    try:
        1 // 0
    except ZeroDivisionError:
        print('inner')
        raise
except ArithmeticError as e:
    print('re-raised to outer:', e)
try:
    try:
        1 // 0
    except:
        print('bare except')
        raise ValueError('new')
except ValueError as e:
    print('new one', e, type(e.__context__).__name__)
for i in range(4):
    try:
        if i == 1:
            continue
        if i == 3:
            break
        print('body', i)
    except Exception:
        pass
    else:
        print('else', i)
x = 0
while True:
    try:
        x += 1
        if x > 2:
            raise StopIteration
    except StopIteration:
        print('stop at', x)
        break
def nested(n):
    if n == 0:
        raise KeyError(n)
    try:
        return nested(n - 1)
    except IndexError:
        return 'wrong'
try:
    nested(20)
except KeyError as e:
    print('deep', e)
