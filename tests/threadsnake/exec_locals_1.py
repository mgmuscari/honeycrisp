# exec() inside a function runs in the session's globals, not the
# function's locals: q is a global after it.
# iigs: 5
def f():
    exec("q = 5")
    return q
print(f())
