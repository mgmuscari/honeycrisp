# zip() and enumerate() over a generator are generators themselves (the
# prelude's), where CPython's are zip and enumerate objects.
# iigs: <class 'generator'> <class 'generator'>
def g():
    yield 1

print(type(zip(g(), [1])), type(enumerate(g())))
