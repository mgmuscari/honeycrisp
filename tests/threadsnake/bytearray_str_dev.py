# A str is bytes, and a slice keeps a bytearray's size (deviations:
# "bytearray"): bytearray(s) takes a str's bytes without an encoding; a
# str is a run of bytes for `in`, slice assignment and +; a slice given a
# different number of bytes, or a non-empty slice deleted, is ValueError.
# iigs: bytearray(b'hi') True False
# iigs: bytearray(b'AB\x00\x00') bytearray(b'AB\x00\x00C')
# iigs: attempt to assign bytes of size 3 to slice of size 2
# iigs: attempt to assign bytes of size 0 to slice of size 2
# iigs: a bytearray's slice can't be deleted (that would change its size)
# iigs: bytearray(b'AB\x00\x00')
print(bytearray('hi'), 'h' in bytearray('hi'), 'x' in bytearray('hi'))
b = bytearray(4)
b[0:2] = 'AB'
print(b, b + 'C')
for v in (bytearray(3), bytearray()):
    try:
        b[0:2] = v
    except ValueError as e:
        print(e)
try:
    del b[1:3]
except ValueError as e:
    print(e)
del b[1:1]
print(b)
