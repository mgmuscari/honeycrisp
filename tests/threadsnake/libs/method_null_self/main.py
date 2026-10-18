# U1-B (threadsnake-graphics): CALL_METHOD with a NULL self (a module's
# attribute, or any non-method) drops the NULL and calls what is below
# it, whatever it is: a Python function by position, by name, with *args
# and **kw; a class (its __init__); a bound method; a builtin that
# redirects on a generator argument (dn_redirect's re-run); a builtin
# whose arguments must be on the stack; an unbound method of a type.
import lib
print(lib.f(), lib.f(1, 2, 3), lib.f(1, b=2), lib.f(*[4, 5]), lib.f(**{'z': 1}))
print(lib.f(0, *(1, 2), c=3, **{'d': 4}))
print(lib.two(1), lib.two(2, 3), lib.two(b=7, a=4))
k = lib.K(3)
print(k.v, lib.K(4).get(1))
lib.bm = k.get
print(lib.bm(10), [lib.bm(i) for i in range(3)])
lib.mx = max
print(lib.mx(x for x in range(5)), lib.mx((x * x for x in range(4)), key=lambda v: -v))
lib.srt = sorted
print(lib.srt((x for x in [3, 1, 2]), reverse=True))
lib.lst = list
lib.tup = tuple
print(lib.lst(x + 1 for x in range(3)), lib.tup(k for k in 'ab'), lib.lst(range(2)))
l = [3, 1, 2]
list.sort(l)
print(l, str.upper('ab'), dict.get({'a': 1}, 'a'))
lib.sum = sum
total = 0
for i in range(50):
    total += lib.sum(j for j in range(i % 4))
print(total)
try:
    lib.two(1, 2, 3)
except TypeError as e:
    print(e)
