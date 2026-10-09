# Recursion as deep as CPython allows (1000 frames, the program's own
# included), then too deep: RecursionError, as CPython says it.
def depth(n):
    if n == 0:
        return 0
    return 1 + depth(n - 1)
print(depth(500))
print(depth(998))

def forever(n):
    return forever(n + 1)
print("before")
forever(0)
print("not reached")
