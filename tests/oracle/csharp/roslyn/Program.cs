// The Roslyn oracle, for tidy's C# formatter. It parses with Roslyn 5.12.0 and formats with CSharpier 1.4.2, as
// CSharpier does:
//
//   dotnet run -c Release -- tree <out> <file or folder>...
//     writes the tree of each .cs and .test file as <out>/<path>.tree, in the text form of
//     crates/tidy/src/csharp/syntax/dump.rs, or <out>/<path>.error with Roslyn's errors
//   dotnet run -c Release -- format <out> [--width=<n>] [--indent=<n>] [--tabs|--tabs=auto] <file or folder>...
//     writes what CSharpier prints for each file as <out>/<path>, or <out>/<path>.error; --tabs=auto uses tabs for
//     the files whose names end with _Tabs, as CSharpier's tests do
//   dotnet run -c Release -- doc [--tabs] <file>
//     prints CSharpier's doc of a file
//
// Paths in <out> are relative to the folder named, or just the file's name.

using System.Reflection;
using System.Text;
using CSharpier.Core;
using CSharpier.Core.CSharp;
using Microsoft.CodeAnalysis;
using Microsoft.CodeAnalysis.CSharp;
using Microsoft.CodeAnalysis.CSharp.Syntax;

var command = args.FirstOrDefault();
var count = 0;
switch (command)
{
    case "tree":
        foreach (var (path, relative) in Inputs(args.Skip(2)))
        {
            count++;
            var text = File.ReadAllText(path);
            var tree = Parse(text);
            var errors = Errors(tree);
            var output = Path.Combine(args[1], relative);
            Directory.CreateDirectory(Path.GetDirectoryName(output)!);
            if (errors.Count > 0)
            {
                File.Delete(output + ".tree");
                File.WriteAllText(output + ".error", string.Join("\n", errors));
                continue;
            }
            File.Delete(output + ".error");
            var dump = new StringBuilder(text.Length * 4);
            Dump.Node(tree.GetRoot(), dump);
            File.WriteAllText(output + ".tree", dump.ToString());
        }
        break;
    case "format":
    {
        var options = args.Skip(2).Where(it => it.StartsWith("--")).ToList();
        int Option(string name, int fallback) =>
            options.FirstOrDefault(it => it.StartsWith($"--{name}=")) is { } option
                ? int.Parse(option[(name.Length + 3)..])
                : fallback;
        var width = Option("width", 100);
        var indent = Option("indent", 4);
        foreach (var (path, relative) in Inputs(args.Skip(2).Where(it => !it.StartsWith("--"))))
        {
            count++;
            var tabs =
                options.Contains("--tabs")
                || (
                    options.Contains("--tabs=auto")
                    && Path.GetFileNameWithoutExtension(path)
                        .EndsWith("_Tabs", StringComparison.Ordinal)
                );
            var result = await CSharpFormatter.FormatAsync(
                File.ReadAllText(path),
                new CodeFormatterOptions
                {
                    Width = width,
                    IndentSize = indent,
                    IndentStyle = tabs ? IndentStyle.Tabs : IndentStyle.Spaces,
                }
            );
            var output = Path.Combine(args[1], relative);
            Directory.CreateDirectory(Path.GetDirectoryName(output)!);
            var errors = result.ErrorDiagnostics.Select(it => it.ToString()).ToList();
            var failure = (string)
                typeof(CodeFormatterResult)
                    .GetProperty("FailureMessage", BindingFlags.Instance | BindingFlags.NonPublic)!
                    .GetValue(result)!;
            if (failure != "")
            {
                errors.Add(failure);
            }
            if (errors.Count > 0)
            {
                File.Delete(output);
                File.WriteAllText(output + ".error", string.Join("\n", errors));
            }
            else
            {
                File.Delete(output + ".error");
                // CSharpier's CLI writes a file back in its own encoding: with a byte order mark if it had one.
                var bom = File.ReadAllBytes(path).AsSpan().StartsWith(Encoding.UTF8.Preamble);
                File.WriteAllText(output, result.Code, new UTF8Encoding(bom));
            }
        }
        break;
    }
    case "doc":
    {
        count++;
        var assembly = typeof(CodeFormatterResult).Assembly;
        var optionsType = assembly.GetType("CSharpier.Core.PrinterOptions")!;
        var formatter = Enum.ToObject(assembly.GetType("CSharpier.Core.Formatter")!, 1);
        var printerOptions = Activator.CreateInstance(
            optionsType,
            BindingFlags.Instance | BindingFlags.Public | BindingFlags.NonPublic,
            null,
            [formatter, XmlWhitespaceSensitivity.Strict],
            null
        )!;
        optionsType.GetProperty("IncludeDocTree")!.SetValue(printerOptions, true);
        optionsType.GetProperty("UseTabs")!.SetValue(printerOptions, args.Contains("--tabs"));
        var format = typeof(CSharpFormatter).GetMethod(
            "FormatAsync",
            BindingFlags.Static | BindingFlags.NonPublic,
            [typeof(string), optionsType]
        )!;
        var task =
            (Task<CodeFormatterResult>)
                format.Invoke(null, [File.ReadAllText(args.Last()), printerOptions])!;
        var result = await task;
        Console.Write(
            typeof(CodeFormatterResult)
                .GetProperty("DocTree", BindingFlags.Instance | BindingFlags.NonPublic)!
                .GetValue(result)
        );
        break;
    }
    default:
        Console.Error.WriteLine(
            "usage: tree <out> <path>... | format <out> [options] <path>... | doc <file>"
        );
        return 1;
}
if (count == 0)
{
    Console.Error.WriteLine("No C# inputs found.");
    return 1;
}
return 0;

static SyntaxTree Parse(string text) =>
    CSharpSyntaxTree.ParseText(
        text,
        new CSharpParseOptions(
            LanguageVersion.Preview,
            DocumentationMode.Diagnose,
            preprocessorSymbols: [],
            kind: SourceCodeKind.Regular
        ).WithFeatures([new KeyValuePair<string, string>("FileBasedProgram", "true")])
    );

static List<string> Errors(SyntaxTree tree) =>
    tree.GetDiagnostics()
        .Where(it => it.Severity == DiagnosticSeverity.Error && it.Id != "CS1029")
        .Select(it => it.ToString())
        .ToList();

static IEnumerable<(string Path, string Relative)> Inputs(IEnumerable<string> paths)
{
    foreach (var path in paths)
    {
        if (Directory.Exists(path))
        {
            foreach (
                var file in Directory
                    .EnumerateFiles(path, "*", SearchOption.AllDirectories)
                    .Where(it =>
                        it.EndsWith(".cs", StringComparison.Ordinal)
                        || (
                            it.EndsWith(".test", StringComparison.Ordinal)
                            && !it.EndsWith(".expected.test", StringComparison.Ordinal)
                            && !it.EndsWith(".actual.test", StringComparison.Ordinal)
                        )
                    )
                    .Order(StringComparer.Ordinal)
            )
            {
                yield return (file, Path.GetRelativePath(path, file));
            }
        }
        else
        {
            yield return (path, Path.GetFileName(path));
        }
    }
}

static class Dump
{
    static readonly Dictionary<(Type, string), PropertyInfo> Properties = [];

    public static void Node(SyntaxNode node, StringBuilder output)
    {
        var flags = 0;
        if (node is DirectiveTriviaSyntax directive)
        {
            flags |= directive.IsActive ? 1 : 0;
            flags |= node is BranchingDirectiveTriviaSyntax { BranchTaken: true } ? 2 : 0;
            flags |= node is ConditionalDirectiveTriviaSyntax { ConditionValue: true } ? 4 : 0;
        }
        output.Append("N ").Append(node.Kind());
        if (flags != 0)
        {
            output.Append(' ').Append(flags);
        }
        output.Append('\n');
        var type = node.GetType();
        foreach (var field in Fields.ByKind[node.Kind()])
        {
            if (!Properties.TryGetValue((type, field), out var property))
            {
                property = type.GetProperty(field, BindingFlags.Instance | BindingFlags.Public)
                    ?? throw new Exception($"{type.Name} has no {field}");
                Properties[(type, field)] = property;
            }
            var value = property.GetValue(node);
            switch (value)
            {
                case null:
                    output.Append("_\n");
                    break;
                case SyntaxToken token:
                    if (token.RawKind == 0)
                        output.Append("_\n");
                    else
                        Token(token, output);
                    break;
                case SyntaxNode child:
                    Node(child, output);
                    break;
                case SyntaxTokenList tokens:
                    List(tokens.Select(it => (SyntaxNodeOrToken)it).ToList(), output);
                    break;
                case SyntaxNodeOrTokenList children:
                    List(children.ToList(), output);
                    break;
                default:
                    var listType = value.GetType();
                    if (listType.Name.StartsWith("SeparatedSyntaxList", StringComparison.Ordinal))
                    {
                        var withSeparators = (SyntaxNodeOrTokenList)
                            listType.GetMethod("GetWithSeparators")!.Invoke(value, [])!;
                        List(withSeparators.ToList(), output);
                    }
                    else if (listType.Name.StartsWith("SyntaxList", StringComparison.Ordinal))
                    {
                        var nodes = ((System.Collections.IEnumerable)value)
                            .Cast<SyntaxNode>()
                            .Select(it => (SyntaxNodeOrToken)it)
                            .ToList();
                        List(nodes, output);
                    }
                    else
                    {
                        throw new Exception($"{type.Name}.{field} is a {listType.Name}");
                    }
                    break;
            }
        }
        output.Append("E\n");
    }

    static void List(List<SyntaxNodeOrToken> children, StringBuilder output)
    {
        if (children.Count == 0)
        {
            output.Append("_\n");
            return;
        }
        output.Append("L\n");
        foreach (var child in children)
        {
            if (child.IsToken)
                Token(child.AsToken(), output);
            else
                Node(child.AsNode()!, output);
        }
        output.Append("E\n");
    }

    static void Token(SyntaxToken token, StringBuilder output)
    {
        output.Append("T ").Append(token.Kind()).Append(' ');
        Json(token.Text, output);
        output.Append('\n');
        Trivia('<', token.LeadingTrivia, output);
        Trivia('>', token.TrailingTrivia, output);
    }

    static void Trivia(char mark, SyntaxTriviaList list, StringBuilder output)
    {
        foreach (var trivia in list)
        {
            // Documentation comments are trivia without a structure in tidy's tree.
            var structure =
                trivia.HasStructure && trivia.GetStructure() is DirectiveTriviaSyntax
                    ? trivia.GetStructure()
                    : null;
            output.Append(mark);
            if (structure != null)
            {
                output.Append('#');
            }
            output.Append(' ').Append(trivia.Kind()).Append(' ');
            Json(trivia.ToFullString(), output);
            output.Append('\n');
            if (structure != null)
            {
                Node(structure, output);
            }
        }
    }

    static void Json(string text, StringBuilder output)
    {
        output.Append('"');
        for (var at = 0; at < text.Length; at++)
        {
            var c = text[at];
            switch (c)
            {
                case '"':
                    output.Append("\\\"");
                    break;
                case '\\':
                    output.Append("\\\\");
                    break;
                case '\n':
                    output.Append("\\n");
                    break;
                case '\r':
                    output.Append("\\r");
                    break;
                case '\t':
                    output.Append("\\t");
                    break;
                default:
                    if (c < 0x20 || c == 0x7f || char.IsSurrogate(c) && !IsPair(text, at))
                        output.Append($"\\u{(int)c:x4}");
                    else
                        output.Append(c);
                    break;
            }
        }
        output.Append('"');
    }

    static bool IsPair(string text, int at) =>
        char.IsHighSurrogate(text[at])
            ? at + 1 < text.Length && char.IsLowSurrogate(text[at + 1])
            : at > 0 && char.IsHighSurrogate(text[at - 1]);
}
