# What `tj` looks like

`tj demo` shows the same in the terminal, with colors. The contests, users and solutions are examples, but the output is real. `just demo-update` generates this directory.

## new

```console
$ tj new abc300 --choice next
created /home/me/abc300
created /home/me/abc300/a
$ cd abc300
$ tj add --choice all
created /home/me/abc300/b
created /home/me/abc300/c
$ tj contest
abc300	AtCoder Beginner Contest 300	https://atcoder.jp/contests/abc300
$ tj tasks
abc300_a	A	N-choice question	https://atcoder.jp/contests/abc300/tasks/abc300_a
abc300_b	B	Same Map in the RPG World	https://atcoder.jp/contests/abc300/tasks/abc300_b
abc300_c	C	Cross	https://atcoder.jp/contests/abc300/tasks/abc300_c
$ cd a
$ tj task
abc300_a	A	N-choice question	https://atcoder.jp/contests/abc300/tasks/abc300_a
```

## download

```console
$ tj download https://atcoder.jp/contests/abc300/tasks/abc300_a
saved 3 cases to test
$ tj download https://atcoder.jp/contests/abc300/tasks/abc300_a
error: test already has test cases
```

## test

```console
$ tj test
AC sample-1 (0.179 s, 2 MB)
AC sample-2 (0.179 s, 2 MB)
AC sample-3 (0.179 s, 2 MB)
3/3 accepted (max 0.179 s, 2 MB)
$ tj test -c ./wrong
AC sample-1 (0.184 s, 2 MB)
RE sample-2 (0.184 s, 2 MB)
input:
0
output:

expected:
0
note:
exit status: 1
WA sample-3 (0.184 s, 2 MB)
input:
2000000000
output:
-294967296
expected:
4000000000
1/3 accepted (max 0.184 s, 2 MB)
$ tj test -i -c ./wrong
1/3 accepted (max 0.006 s, 2 MB)
  AC  sample-1 │ RE sample-2 (0.006 s, 2 MB)
> RE  sample-2 │ input:
  WA  sample-3 │ 0
               │ output:
               │ expected:
               │ 0
               │ note:
               │ exit status: 1
               │ 
               │ 
               │ 
               │ 
               │ 
               │ 
j/k: case  n/N: failure  g/G: ends  space/^B: page  ^D/^U: half  q: quit
$ tj test -c ./wrong --diff sample-3
WA sample-3 (0.004 s, 2 MB)
input:
2000000000
diff:
--- expected
+++ output
@@ -1 +1 @@
-4000000000
+-294967296
0/1 accepted (max 0.004 s, 2 MB)
$ tj test -c ./debug sample-1 sample-2
AC sample-1 (0.028 s, 2 MB)
stderr:
n = 3
AC sample-2 (0.028 s, 2 MB)
stderr:
n = 0
2/2 accepted (max 0.028 s, 2 MB)
$ tj test -c ./slow --tle 0.2 sample-1
TLE sample-1 (0.202 s, 2 MB)
input:
3
output:

expected:
6
0/1 accepted (max 0.202 s, 2 MB)
```

## test-reactive

```console
$ tj test-reactive ./judge
solution: exit status: 0
judge: exit status: 0
```

## generate-input

```console
$ tj generate-input './gen {seed}' -c ./naive --hack ./a.out
saved hack-000
$ tj test hack-000
WA hack-000 (0.003 s, 2 MB)
input:
21
output:
43
expected:
42
0/1 accepted (max 0.003 s, 2 MB)
$ tj generate-input './gen {seed}' -n 2
saved random-000
saved random-001
$ tj generate-output -c ./naive
saved test/random-000.out
saved test/random-001.out
```

## submit

```console
$ cd abc300/a
$ tj submit
copied /home/me/abc300/a/main.cpp to the clipboard
https://atcoder.jp/contests/abc300/submit?taskScreenName=abc300_a
$ tj watch
A - N-choice question (C++23 (GCC 14.2.0)): AC (1 ms, 3520 KB)
```

## standings

```console
# In a window with 60 columns
$ tj standings --contest abc300
abc300: updated 0s ago, next in 60s                         
 rank user               points      time perf   A   B   C  
   11 me                    600   33:33+1  806   o  +1   o
    1 trudy                 600      3:03 1812   o   o   o █
    2 carol                 600      6:06 1519   o   o   o █
    3 alice                 600    9:09+1 1363   o  +1   o █
    4 dave                  600     12:12 1253   o   o   o █
    5 erin                  600     15:15 1165   o   o   o █
    6 frank                 600     18:18 1091   o   o   o █
    7 grace                 600   21:21+1 1026   o  +1   o █
    8 heidi                 600     24:24  967   o   o   o │
    9 ivan                  600     27:27  911   o   o   o │
   10 judy                  600     30:30  858   o   o   o │
   11 me                    600   33:33+1  806   o  +1   o │
   12 mallory               600     36:36  754   o   o   o │
1-12 of 20  j/k: page  ^D/^U: half  g/G: ends  m: me  f: fav
# In a window with 120 columns
$ tj standings --contest abc300
abc300: updated 0s ago, next in 60s                                                                                     
 rank user               points       time perf         A         B         C                                           
   11 me                    600    33:33+1  806     11:11   22:22+1     33:33
    1 trudy                 600       3:03 1812      1:01      2:02      3:03 █
    2 carol                 600       6:06 1519      2:02      4:04      6:06 █
    3 alice                 600     9:09+1 1363      3:03    6:06+1      9:09 █
    4 dave                  600      12:12 1253      4:04      8:08     12:12 █
    5 erin                  600      15:15 1165      5:05     10:10     15:15 █
    6 frank                 600      18:18 1091      6:06     12:12     18:18 █
    7 grace                 600    21:21+1 1026      7:07   14:14+1     21:21 █
    8 heidi                 600      24:24  967      8:08     16:16     24:24 │
    9 ivan                  600      27:27  911      9:09     18:18     27:27 │
   10 judy                  600      30:30  858     10:10     20:20     30:30 │
   11 me                    600    33:33+1  806     11:11   22:22+1     33:33 │
   12 mallory               600      36:36  754     12:12     24:24     36:36 │
1-12 of 20  j/k: page  ^D/^U: half  g/G: ends  m: me  f: favorites  q: quit                                             
$ tj standings --contest abc300 --favorites
abc300: updated 0s ago, next in 60s                                                                                     
 rank user               points       time perf         A         B         C                                           
   11 me                    600    33:33+1  806     11:11   22:22+1     33:33
    3 alice                 600     9:09+1 1363      3:03    6:06+1      9:09  
   11 me                    600    33:33+1  806     11:11   22:22+1     33:33  
   14 bob                   300      28:28  644     14:14     28:28       -2?  
                                                                               
                                                                               
                                                                               
                                                                               
                                                                               
                                                                               
                                                                               
                                                                               
                                                                               
1-3 of 3  j/k: page  ^D/^U: half  g/G: ends  m: me  f: favorites  q: quit                                               
```

## history

```console
$ tj history
┌──────────────────┬────┬─────────────────────────────────────────┐
│ Date             │ AC │ Problems                                │
├──────────────────┼────┼─────────────────────────────────────────┤
│ 2026-06-06 (Sat) │  4 │ abc299A abc299B abc299C abc299D         │
├──────────────────┼────┼─────────────────────────────────────────┤
│ week total       │  4 │                                         │
├──────────────────┼────┼─────────────────────────────────────────┤
│ 2026-06-08 (Mon) │  1 │ arc160A                                 │
│ 2026-06-13 (Sat) │  5 │ abc300A abc300B abc300C abc300D abc300E │
├──────────────────┼────┼─────────────────────────────────────────┤
│ week total       │  6 │                                         │
├──────────────────┼────┼─────────────────────────────────────────┤
│ 2026-06-15 (Mon) │  2 │ abc200E abc200F                         │
│ 2026-06-19 (Fri) │  1 │ agc062A                                 │
│ 2026-06-20 (Sat) │  3 │ abc301A abc301B abc301C                 │
├──────────────────┼────┼─────────────────────────────────────────┤
│ week total       │  6 │                                         │
└──────────────────┴────┴─────────────────────────────────────────┘
```

## session

```console
$ tj session
atcoder: logged in
yukicoder: not logged in
$ tj config-dir
/home/me/.config/tj
$ tj templates
cpp
rust
$ tj url abc300 abc300_a
https://atcoder.jp/contests/abc300/tasks/abc300_a
$ tj format '{ContestID}-{tasklabel}' abc300 A
abc300-a
```

## verify

```console
$ tj verify
verify: double.test.cpp
$ c++ -fwrapv -I /home/me -o /home/me/.verify-helper/cache/build-6rGlN9/a.out double.test.cpp
AC 1 (0.021 s, 1 MB)
AC 2 (0.001 s, 1 MB)
AC 3 (0.001 s, 1 MB)
3/3 accepted (max 0.021 s, 1 MB)
verify: double_int.test.cpp
$ c++ -fwrapv -I /home/me -o /home/me/.verify-helper/cache/build-ISb6bu/a.out double_int.test.cpp
AC 1 (0.034 s, 1 MB)
AC 2 (0.001 s, 1 MB)
WA 3 (0.001 s, 1 MB)
input:
2000000000
output:
-294967296
expected:
4000000000
2/3 accepted (max 0.034 s, 1 MB)
error: double_int.test.cpp: the solution is not accepted
failed: double_int.test.cpp
1 verified, 1 failed, 0 ignored, 0 not run, 0 unchanged
$ tj verify double.test.cpp
0 verified, 0 failed, 0 ignored, 0 not run, 1 unchanged
```
