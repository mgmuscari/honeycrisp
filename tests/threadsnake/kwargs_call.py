# Keyword arguments, keyword-only parameters, *args and **kwargs.
def f(a, b, c=3):
    return (a, b, c)
print(f(1, 2), f(1, b=5), f(c=9, b=8, a=7), f(1, 2, c=0))
def kw(a, *, key=None, reverse=False):
    return a, key, reverse
print(kw(1), kw(1, reverse=True), kw(2, key=len, reverse=1)[2])
def req(*, x, y=2):
    return x * y
print(req(x=5), req(y=3, x=4))
def star(first, *rest):
    return first, rest
print(star(1), star(1, 2, 3), star(*[4, 5, 6]))
def dstar(a, **kw):
    return a, kw
print(dstar(1), dstar(1, b=2, c=3), dstar(a=0, z=26))
def both(*args, **kwargs):
    return args, kwargs
print(both(), both(1, x=2), both(*range(3), **{"p": 1, "q": 2}))
def mixed(a, b=2, *args, c, d=4, **kw):
    return a, b, args, c, d, kw
print(mixed(1, c=3))
print(mixed(1, 2, 3, 4, c=5, e=6))
print(mixed(*(1, 2), c=0, **{"d": 9, "z": 1}))
args = [3, 1, 2]
print(max(*args), sorted(args, reverse=True), sorted(*[args], key=lambda v: -v))
print(*args, sep="-")
print(*"abc", **{"sep": "+", "end": "!\n"})
d = {"sep": ", "}
print(1, 2, **d)
print(*[], *[1], 2, *(3, 4))
lst = []
lst.append(*[5])
add = lst.append
add(*[6])
print(lst)
def order(*a, **k):
    return a, sorted(k.items())
def p(x):
    print("eval", x)
    return [x]
print(order(p(1), a=p(2), *p(3)))
print(order(p(1), *p(2), p(3), b=p(4), **{"c": p(5)}, d=p(6)))
print(len(*["abcd"]), str(*[42]), dict(**{"a": 1}, b=2))
