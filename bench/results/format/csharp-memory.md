# C# formatters in memory

## CSharpier 1.4.3 and tidy

All four builds checked the same [10,656 files](csharp.md) and rejected the same five. Times are medians. Each speedup divides CSharpier's median by the tidy median in the same row.

| Workload             | CSharpier 1.4.3 |  tidy `45ba5ee` |  tidy `cf16ce6` |  tidy `85dcfa8` |
| -------------------- | --------------: | --------------: | --------------: | --------------: |
| In memory, 1 worker  |        44.392 s |  5.134 s (8.6×) | 3.576 s (12.4×) | 3.265 s (13.6×) |
| In memory, 4 workers |        12.915 s |  1.593 s (8.1×) | 1.263 s (10.2×) | 0.864 s (14.9×) |
| CLI, default threads |        61.479 s | 1.571 s (39.1×) | 1.249 s (49.2×) | 1.117 s (55.0×) |

The in-memory benchmarks in `bench/csharp` load the files and warm up on one worker. Each tidy build ran three timed passes before CSharpier and three after it. CSharpier ran five timed passes. Each Rust worker reused one formatter per pass. The .NET workers used `CSharpFormatter.Format`. Rust kept the UTF-8 byte order marks on input and .NET's `File.ReadAllText` removed them.

The CLI row includes process startup, discovery and diagnostics redirected to files. Each tidy build ran ten times after a warmup. CSharpier ran five times. `tidy check --no-config --no-embedded` and `csharpier check` reported the same 8,852 files for formatting and the same five syntax failures. Diagnostic formats and runtime startup costs differ, so the in-memory rows give the closer comparison of formatter speed.

Linux x64, AMD EPYC 9V74, four-CPU quota, Rust 1.98.0 release builds, .NET 10.0.16. One-worker runs were pinned to one logical CPU. The [paired tidy benchmarks](csharp.md#compact-syntax-storage-and-flat-groups) use separate runs to compare revisions.

## Formatter allocations

On the same seven projects, each revision processed 10,656 files, changed 8,852 and rejected five. The last two columns show reductions for `85dcfa8` relative to the previous optimization and the original PR benchmark. The formatter code in `cf16ce6` is identical to `55f3825`.

| One pass                                |     `45ba5ee` |     `cf16ce6` |     `85dcfa8` | Since `cf16ce6` | Since `45ba5ee` |
| --------------------------------------- | ------------: | ------------: | ------------: | --------------: | --------------: |
| Reused formatter, peak live bytes       |    36,443,288 |    26,787,564 |    19,873,824 |           25.8% |           45.5% |
| Reused formatter, total bytes requested |   159,291,947 |    88,594,469 |    61,052,950 |           31.1% |           61.7% |
| Reused formatter, allocation calls      |       389,825 |       274,879 |       245,445 |           10.7% |           37.0% |
| Fresh formatter, peak live bytes        |    30,633,466 |    20,201,857 |    15,511,045 |           23.2% |           49.4% |
| Fresh formatter, total bytes requested  | 8,026,439,647 | 4,202,971,917 | 3,240,290,380 |           22.9% |           59.6% |
| Fresh formatter, allocation calls       |     1,719,107 |       816,010 |       639,104 |           21.7% |           62.8% |

The [allocation example](../../csharp/examples/allocations.rs) loads the UTF-8 files in sorted directory order before counting. Each successful allocation or reallocation counts once, at the full requested size. Peak live bytes exclude the preloaded inputs and allocator overhead. [CLI measurements](csharp.md) include the entire process.

From `bench/csharp`, run `cargo run --release --example allocations -- <corpus>` and repeat with `--fresh` before the path. For this comparison the same benchmark sources were built against all three revisions on Linux x64 with Rust 1.98.0. The timing runs used the ordinary allocator.

## Earlier in-memory measurements

On the [seven-project corpus](csharp.md), both formatters processed 10,656 files and rejected the same five. With one worker, tidy took 3.956 s and CSharpier took 24.856 s at the median, a 6.3× speedup.

| Formatter       |     Best |   Median |
| --------------- | -------: | -------: |
| tidy `2e1e6ab`  |  3.775 s |  3.956 s |
| CSharpier 1.4.3 | 24.594 s | 24.856 s |

The benchmarks in `bench/csharp` loaded the files before timing and ran one warmup followed by three measured passes each. The Rust worker reused one formatter. The .NET worker used `CSharpFormatter.Format`. The Rust inputs included UTF-8 byte order marks, while .NET's `File.ReadAllText` removed them.

Linux x64, Intel Xeon Platinum 8573C, .NET 10.0.15, release builds pinned to one logical CPU. Other work ran on the host during this measurement.
