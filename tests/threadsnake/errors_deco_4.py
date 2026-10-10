# A decorator line ends at its expression: SyntaxError.
print("before")
@print print
def f():
    pass
