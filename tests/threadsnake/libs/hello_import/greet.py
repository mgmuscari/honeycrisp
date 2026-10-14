"""A module to greet with."""
print('greet runs as', __name__)
NAME = 'world'
def hi(who=None):
    return 'hello ' + (who or NAME)
