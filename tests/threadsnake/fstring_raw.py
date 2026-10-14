# A raw f-string's backslash pairs with a quote or a backslash after it,
# and no more (T5 U6c, mailbox #28): rf'\\' ends at its quote.
x = 42
print(repr(rf'{1}\\'), repr(Rf'\\'), repr(fr'a\\'))
print(repr(rf'{x}\\'), repr(fR'..'))
print(repr(rf'\'{x}'), repr(rf"\"{x}"), repr(rf'\d{x}\n'))
