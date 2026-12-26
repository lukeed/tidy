"""Exercise the imported targets with the .NET 10 SDK and a tidy binary."""

from pathlib import Path
from subprocess import run
from sys import argv
from tempfile import TemporaryDirectory

tidy = Path(argv[1]).resolve(strict=True)
with TemporaryDirectory(prefix="tidy build ") as directory:
    root = Path(directory)
    (root / "eng").mkdir()
    (root / "eng/Tidy.targets").write_bytes(Path(__file__).with_name("Tidy.targets").read_bytes())
    (root / "Directory.Build.targets").write_text(
        '<Project><Import Project="eng/Tidy.targets" /></Project>'
    )
    project = root / "Example.csproj"
    project.write_text("""<Project Sdk="Microsoft.NET.Sdk">
  <PropertyGroup>
    <TargetFrameworks>net10.0;net10.0-windows</TargetFrameworks>
  </PropertyGroup>
</Project>
""")
    source = root / "Example.cs"
    source.write_text("class Example{}")
    for folder in ("bin", "obj"):
        (root / folder).mkdir()
        (root / folder / "Ignored.cs").write_text("invalid {")
    generated = root / "Example.g.cs"
    generated.write_text("class Generated{}")

    def build(*args, command=None, fails=False):
        result = run(["dotnet", "build", "-v:n", f"-p:TidyPath={tidy}", *args],
                     cwd=root, capture_output=True, text=True)
        log = result.stdout + result.stderr
        assert (result.returncode != 0) == fails, log
        calls = [line for line in log.splitlines() if line.strip().startswith(f'"{tidy}" ')]
        assert len(calls) == int(command is not None), log
        if command:
            assert f" {command} ." in calls[0], log

    enabled = "-p:TidyEnabled=true"
    build()
    build(enabled, "-p:TidyBypass=true")
    build(enabled, "-p:DesignTimeBuild=true")
    build(enabled, command="check", fails=True)
    assert source.read_text() == "class Example{}"
    build(enabled, "-p:TidyCheck=false", command="up")
    assert source.read_text() == "class Example { }\n"
    assert generated.read_text() == "class Generated{}"
    build(enabled, command="check")
    build(enabled, "-f", "net10.0-windows", command="check")
    project.write_text(project.read_text().replace(
        "<TargetFrameworks>net10.0;net10.0-windows</TargetFrameworks>",
        "<TargetFramework>net10.0</TargetFramework>",
    ))
    build(enabled, command="check")
    source.write_text("class Example {")
    build(enabled, command="check", fails=True)
    assert source.read_text() == "class Example {"
