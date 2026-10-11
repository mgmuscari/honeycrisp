# A generator expression prints without its address, as generators do.
# iigs: <generator object <genexpr>>
# iigs: <generator object f.<locals>.<genexpr>>
print(x for x in [])

def f():
    return (y for y in [])

print(f())
