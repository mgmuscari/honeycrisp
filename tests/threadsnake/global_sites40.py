# T6a U3b (#10): 40 global reads in a loop, each site its own slot; with
# U2's 128 shared lines they thrashed (274 frames to 61): the budget pins it.
# frames: 90
g = 1
def f():
    x = 0
    for i in range(300):
        g
        g
        g
        g
        g
        g
        g
        g
        g
        g
        g
        g
        g
        g
        g
        g
        g
        g
        g
        g
        g
        g
        g
        g
        g
        g
        g
        g
        g
        g
        g
        g
        g
        g
        g
        g
        g
        g
        g
        g
f()
print('ok')
