# T6a U2: a module body binding 200 fresh names, each a new list, so
# STORE_GLOBAL's inserts resize the module's dict while the value waits
# on the stack (and under torture, a collection at each allocation).
src = ''.join('v%d = [%d] * 3\n' % (i, i) for i in range(200))
exec(src)
print(sum(globals()['v%d' % i][2] for i in range(200)))
print(v0, v99, v199)
