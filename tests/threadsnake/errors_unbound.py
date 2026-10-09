# A local read before it is assigned.
count = 0
def tick():
    count += 1
tick()
