# A keyword naming a positional-only parameter, and an unknown one.
def m(a, /):
    pass
m(1, x=2)
