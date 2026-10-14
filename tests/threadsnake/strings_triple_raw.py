"""A module's docstring,
across lines."""
# Triple-quoted and raw strings (T5 U5b), for every literal.
def f():
    """Return one.

    A docstring that spans lines, with 'quotes' and "quotes" in it.
    """
    return 1
class C:
    '''A class's
    docstring.'''
print(f.__doc__)
print(C.__doc__)
print(f(), len("""a
b"""), '''x\ty''', """tab\there""")
s = """line one
line two\
 continued
'single' "double" ''two'' ""two""
"""
print(s)
print(r'\d+\n', len(r'\n'), r"\"", R'\x41', r'a\'b', len(r'\\'))
print(r'''raw
triple\n''')
print('a' r'\b' "c" '''d''' """e""")
print(rf'{1}\n', fr'\t{2}', Rf'{3}', fR'{4}', RF'{5}')
x, y = 1, 2
print(f'''first {x}
second {y +
1} third''')
print(f"""{x!r:>3}
{'''inner'''}""")
print(rf'''{x}\d
\n{y}''')
def g():
    '''   first
       x
    '''
def h():
    '''	tab first
	y'''
def k():
    '''  x  '''
print(repr(g.__doc__), repr(h.__doc__), repr(k.__doc__))
