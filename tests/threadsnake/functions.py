# def, return, locals, recursion.
def factorial(n):
    if n <= 1:
        return 1
    return n * factorial(n - 1)

def fib(n):
    if n < 2:
        return n
    return fib(n - 1) + fib(n - 2)

print(factorial(1), factorial(5), factorial(12))
i = 0
while i < 15:
    print(i, fib(i))
    i += 1

def no_return():
    x = 1

def bare_return(a):
    if a:
        return
    return a

print(no_return(), bare_return(1), bare_return(0))

# locals shadow globals; globals are read when not assigned
g = 10
def reads_global():
    return g + 1
def shadows(g):
    g = g * 2
    return g
print(reads_global(), shadows(3), g)

counter = 0
def bump():
    global counter
    counter += 1
    return counter
bump()
bump()
print(counter)

def many(a, b, c, d):
    return a * 1000 + b * 100 + c * 10 + d
print(many(1, 2, 3, 4))

def greet(name):
    return "hello, " + name
print(greet("iigs"))

def outer(x):
    def inner(y):
        return y * 3
    return inner(x) + 1
print(outer(5))

def ackermann(m, n):
    if m == 0:
        return n + 1
    if n == 0:
        return ackermann(m - 1, 1)
    return ackermann(m - 1, ackermann(m, n - 1))
print(ackermann(2, 3))

f = factorial
print(f(6))
def noargs():
    return 42
print(noargs())
print(len(str(factorial(10))))
