# A builtin type's __format__ is format() itself (deviations: "A builtin
# type's __format__ is format()"): its repr, and a non-str spec's message.
print(int.__format__)
try:
    (5).__format__(1)
except TypeError as e:
    print('TypeError:', e)
# iigs: <built-in function format>
# iigs: TypeError: format() argument 2 must be str, not int
