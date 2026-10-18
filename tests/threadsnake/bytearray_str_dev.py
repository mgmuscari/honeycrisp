# A str is bytes (deviations: "bytearray"): bytearray(s) takes its bytes
# without an encoding, and a str is a run of bytes for `in`.
# iigs: bytearray(b'hi') True False
print(bytearray('hi'), 'h' in bytearray('hi'), 'x' in bytearray('hi'))
