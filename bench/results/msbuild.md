# MSBuild: Serilog

Incremental Release builds of [Serilog](https://github.com/serilog/serilog/tree/271a44aa9742d8ec144c06b33572782e44479840/src/Serilog) for .NET 10, with 113 C# files preformatted so both checks pass. Each time includes the whole `dotnet build --no-restore` process.

| Build                   |  Median |         Range |
| ----------------------- | ------: | ------------: |
| Both checks disabled    | 0.776 s | 0.714–0.830 s |
| Tidy.targets            | 0.879 s | 0.791–0.959 s |
| CSharpier.MsBuild 1.4.3 | 1.424 s | 1.396–1.489 s |

The median build with tidy took 38% less time than with CSharpier. The baseline and tidy ranges overlap. Both integrations were installed in all three runs, with only the named check enabled. The script verifies each formatter invocation in the build log. CSharpier excludes XML and project files to match tidy's C# selection.

Linux x64, Intel Xeon Platinum 8573C, four-CPU quota, .NET SDK 10.0.404, tidy release binary from `2e1e6ab`. One warmup per mode, then six runs each, reversing the order each round.

From the repository root with Git, Python 3 and the .NET 10 SDK on PATH:

```sh
cargo build --release --locked -p tidy --features cli
python3 integrations/msbuild/test.py target/release/tidy
python3 bench/csharp/msbuild.py target/release/tidy
```
