# * and ** inside a display ([*a, 2], (*a, 2), {*a}, {**d, k: v}) come
# later: a SyntaxError, where CPython unpacks them. (Calls take *a and
# **d, and assignment targets take *rest.)
# iigs: SyntaxError: invalid syntax
print([*[1], 2])
