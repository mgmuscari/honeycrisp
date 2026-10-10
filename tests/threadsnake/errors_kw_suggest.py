# CPython 3.13 suggests a close keyword ("Did you mean"); Threadsnake
# stops after the name.
# iigs: TypeError: f() got an unexpected keyword argument 'colour'
def f(*, color=1):
    return color
f(colour=2)
