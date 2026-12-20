# Benchmark

`./run.sh [WORK]` downloads the compilers, the other codecs and the data, builds them, times every codec, and writes `WORK/results`: `report.md`, plots, each timing in `timings.csv`, and the machine's state in `machine.txt`.

It needs x86-64 Linux with AVX2, glibc 2.34 or later, `bash`, coreutils, the commands that `run.sh` checks for, transparent huge pages set to `madvise`, 25 GB of disk below a path without spaces, and 4 GB of memory for each core. The builds take a quarter of an hour on several cores, and the timings about 35 hours of one core. Our own programs also need [Rattle's build](../../../README.md#building-from-source), and `rattle-assembly` is left out on a processor that can't run it. A second run in `WORK` repeats only the timings.

| Variable | Meaning |
|---|---|
| `CORES` | The cores to time on, such as `4,12,20`. Choose idle ones that share no cache. The default is `1`. |
| `REPEATS` | How many times everything is timed. The default is 5. |
| `FILES` | A regular expression, such as `canterbury`, that chooses two or more files to time |
| `MIRROR` | The URL of a folder that has each download under its own name |
| `PROGRAMS` | A folder with our three drivers, built already. Set it to replace the drivers in an existing `WORK`. |
| `RUN_UNDER` | A command, such as a sandbox, that runs each step after the downloads. Give its full path. |

## Codecs

`sources.txt` pins every download, and `build.sh` has the builds. The other codecs run with the machine's own C library.

| Codec | Calls | Build |
|---|---|---|
| `rattle-*`, the three variants | `zip::compress`, `zip::decompress` | O3, with a verdict |
| libdeflate 1.26 | `libdeflate_zlib_compress`, `libdeflate_zlib_decompress` | GCC 16.2 and Clang 23.1, of which each result has the faster. `-O3 -march=native -flto`, with a profile of this benchmark on parts of Silesia. |
| ISA-L 2.32.1 | `isal_deflate_stateless`, `isal_inflate_stateless` | As libdeflate, and NASM 3.02 |
| zlib 1.4, zlib-ng 2.3.3 | `deflate`, `inflate`, with `Z_FINISH` | As libdeflate, and zlib-ng also by GCC without `-flto` |
| zlib-rs 0.6.8 | As zlib | Compiler 1.98, with the matching options and profile, and the feature `avx512` |
| miniz_oxide 0.9.1 | `deflate::core::compress`, `inflate::core::decompress` | The same, with the feature `simd` |
| lean-zip 2f7a63f | `ZlibEncode.compress`, `ZlibDecode.decompress` | As it ships, by `lake build` with Lean 4.35.0-rc2, which uses Clang 23 and `-O3 -flto` |
| `lean-zip-pgo` | As lean-zip | As libdeflate, on the C that Lean makes. Lean's own libraries come built. |

We also time the raw format, which has no header or checksum, by the matching calls. There lean-zip's `inflateSized` is told the output's size. Compare with lean-zip in that format, as its own benchmark does. Its checksum and its decoder for the zlib format are slow, and `rattle-lean-zip` uses our checksum.

We leave out other codecs, such as Zopfli, Wuffs and the forks of zlib by Chromium and Cloudflare.

## Method

A driver runs as `DRIVER TASK LEVEL [SIZE FILE]..`. It reads each file, times one call on it, and writes the output and the time. No process codes a file twice, since the branch predictor and the allocator would learn it, though it may code a file and a piece of it.

- **Warm** processes time a batch of files of all sizes, about 60 MiB. They first code another batch's files under 12 MiB. If none are that small, they first code just the smallest file in that other batch.
- **Fresh** processes time one file, so the call pays for touching its output's pages. Starting the process isn't timed.
- Every codec but lean-zip writes to one buffer of 64 MiB that its driver allocates, in small pages.
- All codecs run on a batch one after the other, on one core. This is repeated five times, with other batches and in another order.
- In each repeat, a task that takes under a second runs up to three times, so an input has 5 to 15 samples. Its speed is the median over repeats of their medians, and we report the geometric mean over inputs.
- The output of every timed call is checked, and each decoder has to refuse a wrong checksum.
- Decoders are timed on the streams of ten encoders and levels, which `codecs.js` lists.
- Memory isn't measured.

These differences are in favor of the other codecs.

- The libraries that `main.c` calls reuse their state, which is in huge pages. Our functions allocate theirs in each call.
- `main.c` first calls a library on no data, so that it can examine the processor. That also loads some of its code. So fresh processes compare our set-up, and lean-zip's, with none. `rattle-assembly` examines nothing, and fails on the wrong processor.
- Our builds have no profile, and only `rattle-assembly` is for a particular processor.
- Our driver reads the clock with system calls, which adds the cost of one to each time. That matters only for the shortest inputs.

These are in ours.

- We tuned our codec on an AMD Zen 5 processor, and on a mix of files like the held-out one. The other codecs' profiles see only the first MiB of each Silesia file.
- lean-zip has to allocate each output, and `inflateSized` zeroes it. Its allocator is told to keep freed memory, and freeing isn't timed.

## Data

- **Held out:** 42 files from 36 public packages and data sets, cut at 32 MiB. Most are as published, some are unzipped or converted, and four join many files. `corpus.js` says how each is made. We didn't tune on them, though we timed most of them before the last changes to the codec and to this benchmark. One change came from those timings: our functions used to allocate their output, which made `decompress` slower than libdeflate. The mix of kinds is our choice, and copies an earlier set that we did tune on.
- **Pieces** of 32 KiB and 4 KiB from those files.
- **Silesia and Canterbury,** which we tuned on. lean-zip's own benchmark uses the same files.

## Results (preliminary)

We ran this on two machines that other programs were using, on 12 cores of each.

- AMD EPYC 9R45 (Zen 5): four repeats, on one core for each L3 cache, with a load of 30 to 47 on 96 cores.
- Intel Xeon 6975P-C: three repeats, with one L3 cache and two threads a core, and a load of 46 to 98 on 192 threads.

Each cell has the speed of `rattle-lean-zip`, `rattle-faster` and `rattle-assembly`, as a multiple of the other codec's at the same level. It is for the raw format over `lean-zip-pgo`, and otherwise for the zlib format. Rows are for AMD and warm processes, unless they say otherwise.

| | Level 6, over `lean-zip-pgo` | Decoding, over `lean-zip-pgo` | Level 6, over libdeflate | Decoding, over libdeflate | Level 1, over ISA-L |
|---|---|---|---|---|---|
| Held out | 2.80, 4.67, 5.76 | 2.51, 4.63, 4.63 | 1.02, 1.69, 2.10 | 0.85, 1.51, 1.56 | 0.60, 1.08, 1.26 |
| Held out, fresh |  |  | 0.97, 1.55, 1.88 | 0.84, 1.28, 1.31 | 0.56, 0.98, 1.14 |
| Silesia | 2.62, 4.44, 5.48 | 2.31, 4.48, 4.49 | 1.07, 1.80, 2.24 | 0.84, 1.59, 1.63 | 0.59, 1.12, 1.33 |
| Canterbury | 3.14, 4.41, 5.17 | 3.10, 5.88, 5.88 | 0.90, 1.27, 1.48 | 0.86, 1.60, 1.63 | 0.57, 0.85, 1.00 |
| Canterbury, fresh |  |  | 0.52, 0.80, 0.88 | 0.57, 0.91, 0.93 | 0.33, 0.59, 0.68 |
| 32 KiB | 3.29, 4.41, 4.92 | 3.10, 5.32, 5.33 | 0.93, 1.23, 1.37 | 0.84, 1.42, 1.45 | 0.71, 0.95, 0.99 |
| 32 KiB, fresh |  |  | 0.48, 0.62, 0.65 | 0.53, 0.76, 0.78 | 0.27, 0.37, 0.38 |
| 4 KiB | 4.38, 6.04, 6.41 | 4.84, 6.54, 6.56 | 0.65, 0.90, 0.95 | 0.75, 1.01, 1.01 | 0.74, 1.17, 1.15 |
| 4 KiB, fresh |  |  | 0.13, 0.21, 0.21 | 0.23, 0.35, 0.36 | 0.12, 0.30, 0.30 |
| Intel: held out | 3.02, 4.69, 5.23 | 2.89, 5.16, 5.18 | 1.02, 1.58, 1.73 | 0.82, 1.41, 1.45 | 0.56, 0.98, 1.00 |
| Intel: held out, fresh |  |  | 0.98, 1.46, 1.62 | 0.83, 1.25, 1.27 | 0.55, 0.93, 0.96 |
| Intel: 32 KiB | 3.70, 4.40, 4.49 | 3.33, 5.57, 5.57 | 0.91, 1.11, 1.09 | 0.79, 1.29, 1.28 | 0.66, 0.81, 0.77 |
| Intel: 4 KiB | 4.41, 5.94, 5.76 | 4.74, 6.64, 6.62 | 0.60, 0.82, 0.76 | 0.66, 0.92, 0.91 | 0.65, 1.00, 0.87 |

- At level 1, ISA-L is as fast as our two faster variants or faster on Intel, on Canterbury, on 32 KiB pieces and on fresh pieces.
- On fresh 4 KiB pieces, every codec but lean-zip is faster than all of ours.
- Speeds moved by about 5% either way between repeats. Against an earlier run on AMD, the multiples on held-out files moved by under 4%.
