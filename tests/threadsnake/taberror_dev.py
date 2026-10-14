# A block that mixes tabs and spaces where CPython raises TabError runs
# (deviations: "No TabError"; the fix is T6a's, mailbox #4).
if True:
        x = 1
	y = 2
print(x + y)
# iigs: 3
