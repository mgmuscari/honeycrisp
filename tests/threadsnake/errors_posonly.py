# Positional-only parameters passed by keyword: all of them named.
def m(a, b, /, c=1):
    pass
m(a=1, c=2, b=2)
