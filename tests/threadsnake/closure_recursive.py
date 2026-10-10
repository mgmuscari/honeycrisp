# A nested function that calls itself by name reads its own name from
# the enclosing function: a closure too.
def outer(n):
    def fact(k):
        if k <= 1:
            return 1
        return k * fact(k - 1)
    return fact(n)
print(outer(5))
