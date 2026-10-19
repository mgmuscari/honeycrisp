# U1: deck imports from its disk (the package's __init__), and says what
# it is.
import deck
print(deck.__name__, deck.VERSION)
print(deck.__doc__.split('\n')[0])
