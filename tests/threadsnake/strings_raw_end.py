# A raw string can't end in an odd backslash: a SyntaxError where CPython
# raises it (its words may differ).
print('never printed')
print(r'abc\')
