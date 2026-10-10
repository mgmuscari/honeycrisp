# A generator prints without its address, as other objects do.
# iigs: <generator object g>
# iigs: <generator object outer.<locals>.inner>
def g():
    yield 1

def outer():
    def inner():
        yield 2
    return inner()

print(g())
print(outer())
