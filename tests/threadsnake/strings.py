# Strings: literals and escapes, + and * (either order), len, str, ==
# and != and ordering, truthiness.
s = "hello"
t = 'world'
print(s + ", " + t + "!")
print(len(s), len(""), len("a\tb\n"))
print("ab" * 3, 3 * "xy", "z" * 0 + "|", "q" * -2 + "|")
print("-" * 20)
print("it's", 'say "hi"', "back\\slash", 'tab\there')
print("line one\nline two")
print(str(42), str(-7), str(0), str(True), str(None), str("same"))
print(str(12) + str(34), len(str(1234567)))
print("abc" == "abc", "abc" == "abd", "abc" != "ab", "a" == 1, 1 == "a")
print("abc" < "abd", "ab" < "abc", "b" > "abc", "" < "a", "a" <= "a", "z" >= "a")
print("A" < "a", "Z" < "a")
e = ""
if e:
    print("not printed")
if not e:
    print("empty is false")
if "x":
    print("x is true")
n = 0
word = ""
while n < 5:
    word = word + str(n)
    n += 1
print(word, len(word))
big = "ab" * 300
print(len(big), len(big * 2))
print(len("\\"), len('\''), len("\""))
print("tricky # not a comment")
