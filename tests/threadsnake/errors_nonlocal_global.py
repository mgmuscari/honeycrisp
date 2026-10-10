# global and nonlocal for one name: a SyntaxError where it is declared.
def o():
    x = 1
    def f():
        global x
        nonlocal x
