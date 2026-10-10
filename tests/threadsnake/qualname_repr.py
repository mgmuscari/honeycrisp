# A function prints with its __qualname__, as CPython's does, but
# without the address CPython adds.
# iigs: <function <lambda>>
# iigs: <function outer.<locals>.inner> <function outer.<locals>.<lambda>>
# iigs: <function outer.<locals>.inner.<locals>.deep>
sq = lambda x: x * x
print(sq)
def outer():
    def inner():
        def deep():
            pass
        return deep
    return inner, lambda: 0
print(outer()[0], outer()[1])
print(outer()[0]())
