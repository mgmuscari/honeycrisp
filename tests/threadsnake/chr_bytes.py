# Strings are bytes: chr() makes one byte, so it takes 0..255.
# iigs: 1 233
# iigs: ValueError: chr() arg not in range(256)
print(len(chr(233)), ord(chr(233)))
print(chr(256))
