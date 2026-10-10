# exec() and eval() run in the session's globals; compile() makes the
# code object they take too.
exec("x = 6 * 7")
print(x)
print(eval("x + 1"), eval(" [1, 2] * 2 "), eval("(lambda a: a * 3)(x)"))
exec("def f(a):\n    return a * 2\n")
print(f(21))
code = compile("y = 5", "<s>", "exec")
exec(code)
print(y)
print(eval(compile("y * 3", "e", "eval")))
exec("for i in range(3):\n    print(i)")
print(exec("1"), eval("None"))
def g():
    return eval("x")
print(g())
n = 0
while n < 3:
    exec("n += 1")
print(n)
src = "z = [k * k for k in range(4)]"
exec(src)
print(z, [eval(str(k)) for k in range(3)])
exec("print('nested', eval('1 + 1'))")
