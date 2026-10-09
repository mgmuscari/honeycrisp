# The enclosing local may be assigned after the nested def; still caught.
# iigs: SyntaxError: closures are not supported yet ('n' is a local of an enclosing function)
def outer():
    def inner():
        return n + 1
    n = 41
    return inner()
print(outer())
