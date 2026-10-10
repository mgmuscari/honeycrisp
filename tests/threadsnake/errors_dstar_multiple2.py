# dstar multiple2: CPython's TypeError text
def g(*a, **k): pass
g(**{'a': 1}, **{'a': 2})
