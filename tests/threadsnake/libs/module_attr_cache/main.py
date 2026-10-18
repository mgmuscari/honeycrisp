# U1-A (threadsnake-graphics): a module attribute's lookup is cached per
# (name, dict) in the name lines, and never shows a stale value: rebound
# at a hot site, deleted at a hot site, a builtin the module's own code
# read (its line holds the builtin) never found as an attribute, a site
# whose receiver changes to another module, and a built-in module's.
import a
import math
out = []
for i in range(6):
    out.append(a.f())
    if i == 1:
        a.f = a.g
    elif i == 3:
        a.f = lambda: 'lam'
print(out)
for i in range(4):
    try:
        out = a.g()
    except AttributeError as e:
        out = str(e)
    print(out)
    if i == 1:
        del a.g
print(a.uses_len('abcd'), a.uses_len('xy'))
try:
    a.len
except AttributeError as e:
    print(e)
try:
    a.len('q')
except AttributeError as e:
    print(e)
m = a
def call():
    return m.f()
print([call() for i in range(3)])
import b as m
print([call() for i in range(3)])
for i in range(4):
    print(math.gcd(12, 18))
    if i == 1:
        math.gcd = lambda x, y: 'mine'
    elif i == 2:
        del math.gcd
        try:
            math.gcd(1, 2)
        except AttributeError as e:
            print(e)
        math.gcd = max
