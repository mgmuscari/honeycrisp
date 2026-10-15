# T6a U2: a module's globals are its own: a function made by exec in
# another dict reads that dict, not the caller's; __globals__ is it.
d = {'n': 1}
exec('def get():\n    return n\n', d)
n = 99
print(d['get'](), d['get'].__globals__ is d)
def mine():
    return n
print(mine(), mine.__globals__ is globals())
len = 5
exec('def ln(s):\n    return len(s)\n', d)
print(d['ln']('abc'))
