# The readers of PNG and JPEG (std/lib/stb.c, std/lib/png.c): how long they were fuzzed

tests/fuzz/image_read.c under ASan and UBSan, on an Apple M3 Ultra, 19 December 2026, all on the same version of the readers. 20 pieces of 20 minutes, each with three processes of libFuzzer and one of the fuzzer's own driver:

| | process-hours | inputs |
|---|---|---|
| libFuzzer | 20.0 | 37.8 million |
| own driver | 6.7 | 64.9 million files, 22.2 million of them decoded to a picture |

Nothing was found. One piece was stopped by a full disk and run again from its start; the stopped one is not counted.

A process of libFuzzer managed 0.63 million inputs on average (0.47 to 0.84). The plan counted on 1.7 million, as in earlier pieces on a less busy machine: 60 processes would then have made about 102 million, so the 37.8 million are 37% of that. The planned time is complete, that number of inputs is not.

After each of two merges that touched std/lib/jpeg.c (only its writer) and std/image.c (file names on Windows) one more such piece ran on the merged files, with nothing found either: 1.9 million inputs of libFuzzer and 4.1 million files together, not counted above.

The coverage had stopped growing: 1647 edges after the first piece, 1648 from piece 12 to the end, and the last four pieces found 3 new inputs together in 12 processes.

An earlier run found a real error in the reader of JPEG files: its smallest input is a test now (tests/ok/std_image.fdg).
