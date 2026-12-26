# C# formatters in memory

On the [seven-project corpus](csharp.md), both formatters processed 10,656 files and rejected the same five. With one worker, tidy took 3.956 s and CSharpier took 24.856 s at the median, a 6.3× speedup.

| Formatter       |     Best |   Median |
| --------------- | -------: | -------: |
| tidy `2e1e6ab`  |  3.775 s |  3.956 s |
| CSharpier 1.4.3 | 24.594 s | 24.856 s |

The benchmarks in `bench/csharp` loaded the files before timing and ran one warmup followed by three measured passes each. The Rust worker reused one formatter. The .NET worker used `CSharpFormatter.Format`. The Rust inputs included UTF-8 byte order marks, while .NET's `File.ReadAllText` removed them.

Linux x64, Intel Xeon Platinum 8573C, .NET 10.0.15, release builds pinned to one logical CPU. Other work ran on the host during this measurement.

## Formatter allocations

On the same seven projects, `55f3825` reduced peak live heap by 26.5% when reusing one formatter and by 34.1% with a new formatter for each file. Both revisions processed 10,656 files, changed 8,852 and rejected the same five.

| One pass                                |     `45ba5ee` |     `55f3825` | Reduction |
| --------------------------------------- | ------------: | ------------: | --------: |
| Reused formatter, peak live bytes       |    36,443,288 |    26,787,564 |     26.5% |
| Reused formatter, total bytes requested |   159,291,947 |    88,594,469 |     44.4% |
| Reused formatter, allocation calls      |       389,825 |       274,879 |     29.5% |
| Fresh formatter, peak live bytes        |    30,633,466 |    20,201,857 |     34.1% |
| Fresh formatter, total bytes requested  | 8,026,439,647 | 4,202,971,917 |     47.6% |
| Fresh formatter, allocation calls       |     1,719,107 |       816,010 |     52.5% |

The [allocation example](../../csharp/examples/allocations.rs) loads the UTF-8 files in sorted directory order before counting. Each successful allocation or reallocation counts once, at the full requested size. Peak live bytes exclude the preloaded inputs and allocator overhead. [CLI measurements](csharp.md) include the entire process.

From `bench/csharp`, run `cargo run --release --example allocations -- <corpus>` and repeat with `--fresh` before the path. For this comparison the same benchmark sources were built against both revisions on Linux x64 with Rust 1.98.0. The timing runs used the ordinary allocator.
