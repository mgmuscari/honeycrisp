# A nested function that calls itself by name reads its own name from the
# enclosing function: that is a closure too, so it is rejected. (Define the
# helper at top level instead.)
# iigs: SyntaxError: closures are not supported yet ('fact' is a local of an enclosing function)
def outer(n):
    def fact(k):
        if k <= 1:
            return 1
        return k * fact(k - 1)
    return fact(n)
print(outer(5))
