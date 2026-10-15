# T6a U10 (T5 #4): indentation is compared at tab size 8 and at tab size
# 1, as CPython's tokenizer does; where they disagree it is TabError, a
# kind of IndentationError. (Was taberror_dev.py: no TabError.)
cases = [
    'if 1:\n        x = 1\n\ty = 2\n',
    'if 1:\n\tx = 1\n        y = 2\n',
    'if 1:\n    if 1:\n\tx = 1\n',
    'if 1:\n\tx = 1\n\ty = 2\nz = 3\n',
    'if 1:\n  \tx = 1\n  \ty = 2\n',
    'if 1:\n\tif 1:\n\t\tx = 1\n\tz = 2\n',
    'if 1:\n\tif 1:\n\t\tx = 1\n        z = 2\n',
    'if 1:\n        if 1:\n\t\tx = 1\n',
]
for c in cases:
    try:
        exec(c)
        print('ran')
    except IndentationError as e:
        print(type(e).__name__, isinstance(e, SyntaxError), issubclass(TabError, IndentationError))
print(issubclass(IndentationError, TabError), TabError.__name__, TabError('x').args)
