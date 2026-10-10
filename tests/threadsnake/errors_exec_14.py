# exec("1", globals=None): a globals argument, by keyword, is the deviation's
# iigs: before
# iigs: TypeError: exec() and eval() run in the session's globals until Threadsnake's modules (T6)
print("before")
exec("1", globals=None)
print("after")
