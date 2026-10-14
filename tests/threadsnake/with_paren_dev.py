# A with's items in brackets (3.10's `with (A() as a, B() as b):`) are a
# SyntaxError in Threadsnake (docs/threadsnake-deviations.md); a bracketed
# expression (`with (A()) as a:`) and the items without brackets work.
# iigs: SyntaxError: invalid syntax
class CM:
    def __enter__(self):
        return 1
    def __exit__(self, *a):
        print('exit', a)
with (CM()) as x, CM() as w:
    print(x, w)
with (CM() as y, CM() as z):
    print(y, z)
