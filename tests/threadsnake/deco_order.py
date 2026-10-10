# Decorators on def: their expressions run top to bottom, before the
# function is made; they apply bottom to top; the name is bound once.
order = []
def tag(name):
    order.append("make " + name)
    def deco(f):
        order.append("apply " + name)
        def wrapper(*args, **kwargs):
            return name + "(" + str(f(*args, **kwargs)) + ")"
        return wrapper
    return deco

@tag("a")
@tag("b")
def f(x, y=2):
    return x * y

print(order)
print(f(3), f(3, y=5))
