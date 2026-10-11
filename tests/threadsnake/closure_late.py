# The enclosing local may be assigned after the nested def.
def outer():
    def inner():
        return n + 1
    n = 41
    return inner()
print(outer())
