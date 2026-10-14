# An f-string's syntax errors are SyntaxErrors where CPython raises them
# (their words may differ: the deviations doc's SyntaxError section).
print('never printed')
print(f'{x!q}')
