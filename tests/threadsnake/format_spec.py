# The format spec mini-language over ints and strs, and format() (T5 U2).
specs = ['', 'd', '5', '<5', '>5', '^5', '^6', '=6', '*<6', '*>6', '*^7', '*=7',
         '+', '-', ' ', '+6', ' 6', '=+6', '06', '+06', '08,', '09,', '010,',
         '012_', ',', '_', '#x', '#X', '#o', '#b', 'x', 'X', 'o', 'b', '#010x',
         '#012_x', '_b', '#_b', '_o', '_x', 'n', '#d', '<05', '^05', '0=8',
         'c', '>4c', '^5c', '07,', '-08,']
for v in (0, 7, 97, -97, 1234567, -1234567, 1073741823, -1073741824):
    for s in specs:
        if s.endswith('c') and not 0 <= v < 256:
            continue
        print(repr(s), repr(format(v, s)))
for s in ('', 's', '5', '<5', '>5', '^5', '^6', '*^7', '.2', '5.1', '>5.1', '.0', 'x^7', '05', '0>5', '^05', '.10'):
    print(repr(s), repr(format('abc', s)), repr(format('', s)))
print(format(True), format(False), format(True, 'd'), format(True, '>5'), format(True, '^7'), format(False, 'x'))
print(format(None), format([1, 'a']), format((1,)), format({'k': 2}), format(range(3)), format(ValueError('x')))
print(format(5), format('s'), format(-3, ''))
print(format(int), format(len, ''), format(KeyError('k')))
