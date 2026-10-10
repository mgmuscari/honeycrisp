# A nested function reads a local of the function around it: a closure,
# not a global of the same name.
x = 'global'
def outer(x):
    def inner():
        return x
    return inner()
print(outer('local'))
