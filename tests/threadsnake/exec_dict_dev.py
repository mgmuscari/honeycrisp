# T6a U2 (#5.1c), deviations: a locals other than None or the globals is
# refused; a code object runs in the module it was compiled in, so
# exec(code, d) for another d is refused; locals= by keyword is refused;
# exec(s, d) adds no __builtins__ to d. (docs/threadsnake-deviations.md)
# iigs: TypeError: exec() and eval() take no locals but their globals in Threadsnake
# iigs: TypeError: a code object runs in the module it was compiled in, in Threadsnake
# iigs: TypeError: exec() got an unexpected keyword argument 'locals'
# iigs: ['x']
for f in (lambda: exec("1", {}, {}),
          lambda: exec(compile("1", "s", "exec"), {}),
          lambda: exec("1", locals={})):
    try:
        f()
    except TypeError as e:
        print('TypeError:', e)
d = {}
exec("x = 1", d)
print(sorted(d))
