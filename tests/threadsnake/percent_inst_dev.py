# % with an instance to print or index: the SystemError until T5 U5 sends
# it to bytecode (deviations: the NOPL format line).
class P:
    def __str__(self):
        return 'S'
    def __rmod__(self, o):
        return 'R'
class G:
    def __getitem__(self, k):
        return k
print('abc' % G())
try:
    print('abc' % P())
except TypeError as e:
    print('TypeError:', e)
print('%s' % P())
# iigs: abc
# iigs: TypeError: not all arguments converted during string formatting
# iigs: SystemError: a Python frame is needed outside a restartable operation
