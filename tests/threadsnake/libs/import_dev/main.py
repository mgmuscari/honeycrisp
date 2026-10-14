# T6a U6, deviations (docs/threadsnake-deviations.md): a module's file is
# its path on the disk ('/greet.py'), so its repr and ImportError's text
# name that, where CPython names the host's path.
# iigs: <module 'greet' from '/greet.py'> /greet.py
# iigs: cannot import name 'Y' from 'circ_a' (consider renaming '/circ_a.py' if it has the same name as a library you intended to import)
# iigs: ImportError: cannot import name 'nope' from 'greet' (/greet.py)
import greet
print(greet, greet.__file__)
import circ_a
from greet import nope
