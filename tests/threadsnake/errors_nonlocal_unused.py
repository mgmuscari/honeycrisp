# nonlocal with no binding around it, even unused: a SyntaxError.
y = 1
def f():
    nonlocal y
