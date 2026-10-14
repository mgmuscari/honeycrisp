# A comprehension in a class body sees the class's names in Threadsnake:
# its loads are the class body's (LOAD_NAME). CPython 3.13 gives it a
# scope of its own past the first iterable, so x there is the global, or
# a NameError when there is none.
# iigs: [1, 1]
x = 5
class A:
    x = 1
    ys = [x for _ in range(2)]
print(A.ys)
