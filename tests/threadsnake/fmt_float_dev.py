# There are no floats, so the float presentation types raise ValueError
# on an int, where CPython converts it (deviations: Formatting has no
# float types). CPython's own errors stay CPython's (the last lines).
def t(f, *a):
    try:
        print(repr(f(*a)))
    except ValueError as e:
        print('ValueError:', e)
for c in 'eEfFgG%':
    t(format, 5, c)
t(format, 5, '.2f')
t(format, 5, '>10.3e')
for c in 'eEfFgG':
    t(lambda c: ('%' + c) % 5, c)
t(lambda: '%.2f' % 42)
t(lambda: '{:.2f}'.format(5))
t(lambda: '{0:>8.1%}'.format(5))
t(format, 5, '.2')
t(format, 'a', 'f')
# iigs: ValueError: Threadsnake has no floats: format code 'e'
# iigs: ValueError: Threadsnake has no floats: format code 'E'
# iigs: ValueError: Threadsnake has no floats: format code 'f'
# iigs: ValueError: Threadsnake has no floats: format code 'F'
# iigs: ValueError: Threadsnake has no floats: format code 'g'
# iigs: ValueError: Threadsnake has no floats: format code 'G'
# iigs: ValueError: Threadsnake has no floats: format code '%'
# iigs: ValueError: Threadsnake has no floats: format code 'f'
# iigs: ValueError: Threadsnake has no floats: format code 'e'
# iigs: ValueError: Threadsnake has no floats: format code 'e'
# iigs: ValueError: Threadsnake has no floats: format code 'E'
# iigs: ValueError: Threadsnake has no floats: format code 'f'
# iigs: ValueError: Threadsnake has no floats: format code 'F'
# iigs: ValueError: Threadsnake has no floats: format code 'g'
# iigs: ValueError: Threadsnake has no floats: format code 'G'
# iigs: ValueError: Threadsnake has no floats: format code 'f'
# iigs: ValueError: Threadsnake has no floats: format code 'f'
# iigs: ValueError: Threadsnake has no floats: format code '%'
# iigs: ValueError: Precision not allowed in integer format specifier
# iigs: ValueError: Unknown format code 'f' for object of type 'str'
