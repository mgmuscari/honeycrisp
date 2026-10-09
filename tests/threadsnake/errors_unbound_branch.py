# An assignment that never runs still makes the name local: the global
# x is not read.
x = 5
def f():
    if False:
        x = 1
    return x
print("before")
print(f())
