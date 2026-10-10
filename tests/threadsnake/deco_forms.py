# A decorator is any expression (PEP 614): a name, a call, an attribute,
# a subscript, a lambda in parentheses.
registry = []
def register(f):
    registry.append(f)
    return f

@register
def g():
    return 1

print(len(registry), registry[0] is g, g())

def k(f):
    return 42
d = {"k": k}

@d["k"]
def h():
    pass

print(h)

@(lambda f: f)
def i():
    return 7

print(i())

def twice(f):
    return lambda x: f(f(x))

@twice
@twice
def inc(x):
    return x + 1

print(inc(0))
