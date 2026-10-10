# Keyword arguments to a function written in Python come in Tier 2.
# iigs: TypeError: f() got keyword arguments, which Threadsnake does not support yet
def f(a):
    return a
print(f(a=1))
