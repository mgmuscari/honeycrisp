# T6a U7b (#29.1, #30.1): in one directory a package, NAME/__init__.py,
# comes before a module, NAME.py, as CPython's FileFinder takes them.
import both
print(both.WHICH, hasattr(both, '__path__'))
