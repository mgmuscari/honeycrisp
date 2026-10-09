# Assigning to something that is not a name is a SyntaxError (the oracle
# compares SyntaxErrors by type: CPython's message names what it is).
print("never")
5 = x
