# A bare except must come last.
print('never')
try:
    pass
except:
    pass
except ValueError:
    pass
