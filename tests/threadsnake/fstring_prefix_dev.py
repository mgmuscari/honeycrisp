# rf'' and fr'', and triple-quoted f-strings, aren't built: the lexer
# has no r or b prefix, and no literal across lines (deviations).
try:
    exec("print(rf'{1}')")
except SyntaxError:
    print('SyntaxError')
try:
    exec("print(f'''{1}''')")
except SyntaxError:
    print('SyntaxError')
# iigs: SyntaxError
# iigs: SyntaxError
