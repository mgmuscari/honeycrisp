# Every escape CPython decodes in a str literal, and adjacent literals
# joined into one ('a' 'b' is 'ab'), across lines inside brackets too.
print('A\x41B', '\x7a', '\101\102', '\0' == '\x00', '\7' == '\a')
print(len('\a\b\f\v\r\t\n\0\\'), '\a' == '\x07', '\b' == '\x08')
print('\f' == '\x0c', '\v' == '\x0b', '\12' == '\n', '\1234' == 'S4')
print('a' 'b', "c" 'd' "e", len('x' 'yz'))
msg = ('one, '
       'two, '   # a comment between
       "three")
print(msg)
print('it' "'s", 'q\q')
