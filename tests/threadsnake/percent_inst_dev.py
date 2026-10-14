# % whose mapping is an instance, when the format looks a key up in it:
# the SystemError (deviations: the NOPL format line).
class P:
    def __str__(self):
        return 'S'
class G:
    def __getitem__(self, k):
        return P()
print('%(a)s' % {'a': P()})
print('%(a)d' % G() if False else 'ok')
print('%(a)s' % G())
# iigs: S
# iigs: ok
# iigs: SystemError: a Python frame is needed outside a restartable operation
