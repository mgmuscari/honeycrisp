# The block limit (21, CPython 3.13's) counts per code unit: 11 nested
# loops around a def whose body nests 11 more compile and run (#59).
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
                       print('inner')
           f()
