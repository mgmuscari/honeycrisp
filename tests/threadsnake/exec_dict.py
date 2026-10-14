# T6a U2 (#5.1c): exec() and eval() with a dict of globals (the
# deviation they had until modules is gone).
d = {}
exec("x = 1", d)
print(d['x'])
d2 = {'a': 4}
exec("b = a + 1", d2)
print(d2['b'])
print(eval("a * 10", d2))
print(eval("a", {'a': 7}, None))
d3 = {}
exec("y = 2", d3, d3)
print(d3['y'])
exec("z = 3", globals=d3)
print(d3['z'])
print(eval("1 + 1", None))
exec("1", globals=None)
q = 9
exec("q = q + 1", globals())
print(q)
def f():
    return eval("q")
print(f())
for bad in (5, 'x', [1]):
    try:
        exec("1", bad)
    except TypeError as e:
        print(e)
    try:
        eval("1", bad)
    except TypeError as e:
        print(e)
try:
    exec("1", {}, 5)
except TypeError as e:
    print(e)
try:
    eval("1", {}, 5)
except TypeError as e:
    print(e)
