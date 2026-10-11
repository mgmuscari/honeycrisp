# 22 nested loops inside one def, itself in a loop: still a SyntaxError,
# as CPython's (the limit is per code unit, #59).
for _ in [0]:
 def f():
  for _ in [0]:
   for _ in [0]:
    for _ in [0]:
     for _ in [0]:
      for _ in [0]:
       for _ in [0]:
        for _ in [0]:
         for _ in [0]:
          for _ in [0]:
           for _ in [0]:
            for _ in [0]:
             for _ in [0]:
              for _ in [0]:
               for _ in [0]:
                for _ in [0]:
                 for _ in [0]:
                  for _ in [0]:
                   for _ in [0]:
                    for _ in [0]:
                     for _ in [0]:
                      for _ in [0]:
                       for _ in [0]:
                        x = 1
 f()
print('ran')
