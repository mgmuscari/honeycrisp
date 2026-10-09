# A nested function reading a local of the function around it needs a
# closure, which Threadsnake does not have yet: it says so when compiling,
# instead of reading a global of the same name.
# iigs: SyntaxError: closures are not supported yet ('x' is a local of an enclosing function)
x = 'global'
def outer(x):
    def inner():
        return x
    return inner()
print(outer('local'))
