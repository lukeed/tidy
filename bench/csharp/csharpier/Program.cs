// Formats C# files that are already in memory with CSharpier 1.4.3, with no process to start and no files to read or
// write: what ../src/main.rs does for tidy, so the two compare formatter to formatter.
//
//   dotnet run -c Release -- <paths...> [--runs <n>] [--threads <n,...>]
//
// It reads every .cs file under the paths, formats them all once to warm up the JIT, and then, for each count of
// threads, formats them --runs times, with CSharpFormatter.Format as CSharpier's CLI calls it. It prints a line of
// JSON: the files, their bytes, how many CSharpier rejects, and the best and median time of each count of threads, in
// milliseconds, with the versions of CSharpier and .NET it ran.

using System.Collections.Concurrent;
using System.Diagnostics;
using System.Text;
using System.Text.Json;
using CSharpier.Core;
using CSharpier.Core.CSharp;

var arguments = args.ToList();
string? Option(string name)
{
    var at = arguments.IndexOf(name);
    if (at < 0 || at + 1 >= arguments.Count)
    {
        return null;
    }
    var value = arguments[at + 1];
    arguments.RemoveRange(at, 2);
    return value;
}

var runs = int.Parse(Option("--runs") ?? "5");
var threads = (Option("--threads") ?? $"1,{Environment.ProcessorCount}")
    .Split(',')
    .Select(int.Parse)
    .ToArray();
var texts = arguments
    .SelectMany(path =>
        File.Exists(path)
            ? new[] { path }
            : Directory
                .EnumerateFiles(path, "*.cs", SearchOption.AllDirectories)
                .Order(StringComparer.Ordinal)
                .ToArray()
    )
    .Select(File.ReadAllText)
    .ToArray();
var bytes = texts.Sum(text => (long)Encoding.UTF8.GetByteCount(text));
var options = new CodeFormatterOptions();

int Pass(int count)
{
    var rejects = 0;
    // Load-balanced, so each worker takes the next file, as tidy's do; an array alone splits into fixed ranges.
    Parallel.ForEach(
        Partitioner.Create(texts, loadBalance: true),
        new ParallelOptions { MaxDegreeOfParallelism = count },
        text =>
        {
            if (CSharpFormatter.Format(text, options).ErrorDiagnostics.Any())
            {
                Interlocked.Increment(ref rejects);
            }
        }
    );
    return rejects;
}

var rejected = Pass(1);
var results = threads.Select(count =>
{
    var times = Enumerable
        .Range(0, runs)
        .Select(_ =>
        {
            var watch = Stopwatch.StartNew();
            Pass(count);
            return watch.Elapsed.TotalMilliseconds;
        })
        .Order()
        .ToArray();
    return new
    {
        threads = count,
        best = times[0],
        median = times[times.Length / 2],
    };
});
Console.WriteLine(
    JsonSerializer.Serialize(
        new
        {
            csharpier = typeof(CodeFormatterOptions).Assembly.GetName().Version!.ToString(3),
            runtime = Environment.Version.ToString(),
            files = texts.Length,
            bytes,
            rejects = rejected,
            results = results.ToArray(),
        }
    )
);
