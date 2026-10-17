# T7b U8 (#26): a file left open is saved when the program ends, as
# CPython's exit closes it; an uncaught exception ends it the same way.
# writes
# frames: 8000
f = open('left_open.txt', 'w')
f.write('never closed\n')
f.write('but saved at the end\n')
raise ValueError('the program stops here')
