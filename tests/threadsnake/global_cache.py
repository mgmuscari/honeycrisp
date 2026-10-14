# T6a U2: the global cache (modules.s) never shows a stale value: a
# global rebound, deleted and bound again, the module's dict resized and
# cleared of a name, and a builtin shadowed and unshadowed, all while a
# loop reads them.
x = 1
def rd():
    return x
out = []
for i in range(6):
    out.append(rd())
    if i == 1:
        x = 10
    elif i == 2:
        del x
        x = 20
    elif i == 3:
        for k in range(40):
            globals()['pad%d' % k] = k
    elif i == 4:
        globals()['x'] = 40
print(out, rd())
def ln(s):
    return len(s)
res = []
for i in range(5):
    res.append(ln('abc'))
    if i == 1:
        len = lambda s: 99
    elif i == 3:
        del len
print(res)
y = 5
def gy():
    return y
print(gy())
del globals()['y']
try:
    gy()
except NameError as e:
    print(e)
globals().update({'y': 7})
print(gy())
globals().pop('y')
try:
    gy()
except NameError as e:
    print(e)
globals().setdefault('y', 8)
print(gy())
