# The @ operator (matrix multiplication) comes with T4 (__matmul__); until
# then it is a SyntaxError, where CPython raises TypeError for ints.
# iigs: SyntaxError: invalid syntax
print("before")
print(1 @ 2)
