# T6a U7b, a deviation (docs/threadsnake-deviations.md): a folder without
# __init__.py is a namespace package in CPython; here it isn't a package.
# iigs: No module named 'ns'
try:
    import ns.mod
    print(ns.mod.X)
except ModuleNotFoundError as e:
    print(e)
