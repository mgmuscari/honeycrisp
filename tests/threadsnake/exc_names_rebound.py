# An exception class's name is a builtin: rebound, then deleted, it is
# the class again; deleting the builtin itself is a NameError.
KeyboardInterrupt = 5
print(KeyboardInterrupt)
del KeyboardInterrupt
print(KeyboardInterrupt, KeyboardInterrupt('back'))
del KeyboardInterrupt
