# An error's message is as long as CPython's, past 16 KB (mailbox #26):
# caught, its str(); uncaught, its line.
try:
    [].index('y' * 20000)
except ValueError as e:
    print(len(str(e)), str(e)[-20:])
try:
    int('z' * 300)
except ValueError as e:
    print(len(str(e)))
[].index('q' * 20000)
