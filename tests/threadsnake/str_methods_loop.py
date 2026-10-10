# The str methods run in bank $FC, each call through a long veneer and
# back: thousands of calls (and errors caught nowhere but by the loop's
# own checks) leave the native stack as it was, so a deep repr after them
# still has all its room (mailbox #18).
# frames: 6000
# torture: skip
s = "Hello, World a b c"
n = 0
for i in range(2500):
    n += len(s.split()) + s.find("W") + len(s.upper()) + s.count("l")
    if s.startswith("He") and s.endswith("c"):
        n += 1
    n += len(s.replace("l", "L")) + len("-".join(["x", "y"]))
print(n)
x = []
for i in range(500):
    x = [x]
print(len(repr(x)))
