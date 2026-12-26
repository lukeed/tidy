# C# formatter checks

## CSharpier 1.4.3

On Linux x64, tidy matched CSharpier 1.4.3 byte for byte on all 10,651 accepted files. Both rejected the same five files. Of the accepted files, 8,852 changed on the first pass and 17 changed again on the second. Both passes matched. All 217 C# fixtures matched Roslyn 5.12.0 trees, CSharpier output and fixture expectations.

The corpus contains 10,656 nonempty C# files (98,931,732 bytes), selected with the filters in `bench/run.ts`. One empty file was excluded.

| Repository         | Revision  |
| ------------------ | --------- |
| Newtonsoft.Json    | `52fa3ae` |
| AutoMapper         | `6fb123e` |
| Polly              | `2f2627d` |
| Serilog            | `f951c20` |
| MessagePack-CSharp | `75d8c28` |
| CSharpier          | `f228d9a` |
| Aspire             | `3caeff7` |

## Compact syntax storage and flat groups

`85dcfa8` stores nodes in 20 bytes and tokens in 24 bytes, reuses the token buffer across preprocessor branches and writes eligible groups as one run when they fit. The public formatter and worker model stayed the same.

Against `cf16ce6`, output and diagnostics matched for all seven projects and the [two additional projects](#ef-core-and-aspnet-core). Full verification parses on the seven projects fell from 1,293 to 253, counting preprocessor branches. Rechecking all 9,059 locally verified passes with a full parse and tree comparison found no differences.

| Workload                      | Pairs | `cf16ce6` | `85dcfa8` | Less time | Paired speedup |
| ----------------------------- | ----: | --------: | --------: | --------: | -------------: |
| CLI, default threads          |    64 |   1.285 s |   1.091 s |     15.1% |         1.170× |
| CLI, one thread               |    64 |   4.211 s |   3.592 s |     14.7% |         1.203× |
| In memory, one worker         |    64 |   4.018 s |   3.416 s |     15.0% |         1.189× |
| In memory, four workers       |    64 |   1.175 s |   0.887 s |     24.5% |         1.284× |
| CLI, second pass              |    24 |   1.109 s |   0.937 s |     15.5% |         1.161× |
| CLI, EF Core and ASP.NET Core |    24 |   1.494 s |   1.252 s |     16.3% |         1.234× |

Each time is the median wall time for that build. The last column divides the old time by the new time **within each pair**, then takes the median of those ratios. On this shared machine, the default CLI showed 17.8% higher throughput by the ratio of the two medians and 17.0% by the median of the paired ratios.

Linux x64, AMD EPYC 9V74, four-CPU quota, Rust 1.98.0 release builds. Each series started with an untimed pair. Pairs ran in randomized order, with each build going first equally often. Single-worker runs were pinned to one logical CPU. The commands and file sets match the [previous comparison](#checking-local-edits-and-reusing-buffers). The last two rows use default threading.

In a separate CPU time check, two processes pinned to one CPU alternated in random order on the same 96 batches of roughly 1 MB. Each process reused a formatter across the corpus. Across 16 passes after warmup, median CPU time fell from 4.304 s to 3.455 s (19.7% less CPU time, 24.6% higher throughput).

Median peak resident memory on the seven projects fell 17.3% (69.9 to 57.8 MiB) for the default CLI and 12.4% (30.9 to 27.0 MiB) on one thread. On EF Core and ASP.NET Core it fell 15.3% (85.0 to 72.0 MiB). With one reused formatter, peak live heap on those two projects fell 34.2%. See the [CSharpier comparison and allocation counts](csharp-memory.md).

## Checking local edits and reusing buffers

Both tidy builds produced identical output and diagnostics for the seven projects. Both rejected the same five inputs and agreed on both passes for all 10,651 accepted files. Full verification parses fell from 6,605 to 1,293, counting preprocessor branches. Rechecking all 8,019 passes that used local verification with a full parse and syntax comparison found no differences.

| Workload                          | Pairs | `45ba5ee` | `55f3825` | Less time |
| --------------------------------- | ----: | --------: | --------: | --------: |
| CLI, default threads              |    32 |   1.535 s |   1.154 s |     24.8% |
| CLI, one thread                   |    20 |   5.722 s |   4.119 s |     28.0% |
| In memory, one worker             |    18 |   4.644 s |   3.699 s |     20.4% |
| In memory, four workers           |    14 |   1.424 s |   1.055 s |     25.9% |
| CLI, default threads, second pass |    16 |   1.020 s |   0.945 s |      7.3% |

The last row uses the 10,651 outputs of the first pass. Only 17 changed again. Unchanged files already skip verification, so there is less work to save on those inputs.

Linux x64, AMD EPYC 9V74, four-CPU quota, Rust 1.98.0 release builds. The table shows median wall times. After one warmup pair, the order of the two binaries alternated between pairs. Single-worker runs were pinned to one logical CPU.

CLI times include startup, discovery and diagnostics redirected to files for `tidy check --no-config --no-embedded`, with and without `--threads 1`. The in-memory benchmark in `bench/csharp` ran with `--runs 1` and `--threads 1` or `--threads 4`. Each benchmark process loaded the files and warmed up the formatter before timing.

Median peak resident memory for the full CLI on the original corpus fell 3.7% (from 74.9 to 72.1 MiB) with default threads and 16.5% (from 37.6 to 31.4 MiB) with one thread. See [formatter allocations](csharp-memory.md#formatter-allocations) for the heap measurements.

## EF Core and ASP.NET Core

A separate check covered 16,734 C# files from [EF Core `35e8842`](https://github.com/dotnet/efcore/tree/35e8842891a4c3dbbd5328457031a4e046b4463f) and [ASP.NET Core `62f6ef6`](https://github.com/dotnet/aspnetcore/tree/62f6ef6d113884f6d3362c15f1270e97d99f4667). `45ba5ee` and `55f3825` rejected the same eight files. Output and diagnostics matched on both default passes and in a separate run with tabs, width 76 and generated code enabled.

Across 18 alternating pairs, median CLI time with default threading fell from 1.716 s to 1.286 s (25.0%). Median peak resident memory fell 13.7%. With one reused formatter, peak live heap fell 21.1% and total bytes requested fell 37.2%.

## Earlier CLI measurements

| Check                     | Runs |   Median |           Range |
| ------------------------- | ---: | -------: | --------------: |
| tidy `5d8b43e`            |   10 |  1.250 s |   1.230–1.403 s |
| tidy `2e1e6ab`            |   10 |  1.310 s |   1.230–1.641 s |
| tidy `5d8b43e` (1 thread) |   10 |  4.004 s |   3.895–4.132 s |
| tidy `2e1e6ab` (1 thread) |   10 |  4.056 s |   3.857–4.683 s |
| CSharpier 1.4.3           |    2 | 31.198 s | 31.150–31.246 s |

Linux x64, Intel Xeon Platinum 8573C, four-CPU quota, Rust 1.98.0 release builds, .NET 10.0.15. Each command ran once to warm up. The tidy builds ran in alternating order on the same files in tmpfs. CSharpier ran separately on the same machine and corpus. Times include process startup, validation and diagnostics redirected to files.

The commands were `tidy check --no-config --no-embedded` with and without `--threads 1`, and `csharpier check`. Both tools reported formatting differences and invalid input. The [in-memory benchmark](csharp-memory.md) excludes file discovery and process startup.

Compared with the previous PR build, median wall time increased by 4.8% with default threading and 1.3% on one thread. In ten additional alternating pairs with both binaries pinned to CPUs 0–3, the default-thread median fell from 1.658 s to 1.639 s. The direction changed with CPU affinity, so these runs cannot rule out a small regression.

The three 40-level trailing lambda cases from CSharpier 1.4.3 exceeded a 10-second timeout together on the old Rust oracle. The new oracle matched all three and a 250-term binary expression in under 10 ms. The old printer rejected that expression at its fixed depth limit.
