"""Run with Python 3, Git, the .NET 10 SDK and a release tidy binary as the argument."""

from pathlib import Path
from statistics import median
from subprocess import run
from sys import argv
from tempfile import TemporaryDirectory
from time import perf_counter

revision = "271a44aa9742d8ec144c06b33572782e44479840"
targets = Path(__file__).resolve().parents[2] / "integrations/msbuild/Tidy.targets"
tidy = Path(argv[1]).resolve(strict=True)

with TemporaryDirectory() as directory:
    root = Path(directory)
    run(["git", "init", "-q", root], check=True)
    run(["git", "fetch", "-q", "--depth=1", "https://github.com/serilog/serilog.git", revision],
        cwd=root, check=True)
    run(["git", "checkout", "-q", "--detach", revision], cwd=root, check=True)
    project = root / "src/Serilog"
    (root / "Tidy.targets").write_bytes(targets.read_bytes())
    (root / "Directory.Build.targets").write_text("""<Project>
  <ItemGroup>
    <PackageReference Include="CSharpier.MsBuild" Version="1.4.3" PrivateAssets="all" />
  </ItemGroup>
  <Import Project="Tidy.targets" />
</Project>
""")
    (project / ".csharpierignore").write_text("*.xml\n*.targets\n*.csproj\n*.props\nbin/\nobj/\n")
    run([tidy, "up", project, "--include", "*.cs", "--exclude", "**/{bin,obj}/**"],
        check=True, capture_output=True)

    # Invoke from outside Serilog's global.json to select the caller's SDK.
    args = [project / "Serilog.csproj", "-p:TargetFrameworks=net10.0"]
    run(["dotnet", "restore", *args], check=True)
    build = ["dotnet", "build", *args, "--no-restore", "-c", "Release", "-v:n",
             f"-p:TidyPath={tidy}", "-p:CSharpier_Check=true"]
    modes = {
        "baseline": ["-p:CSharpier_Bypass=true"],
        "tidy": ["-p:CSharpier_Bypass=true", "-p:TidyEnabled=true"],
        "CSharpier": [],
    }
    samples = {name: [] for name in modes}
    for batch in range(7):
        for name in (modes if batch % 2 == 0 else reversed(modes)):
            start = perf_counter()
            result = run(build + modes[name], capture_output=True, text=True)
            elapsed = perf_counter() - start
            if result.returncode:
                raise SystemExit(result.stdout + result.stderr)
            if result.stdout.count('check . --include "*.cs"') != int(name == "tidy") or (
                result.stdout.count('CSharpier.dll" check') != int(name == "CSharpier")
            ):
                raise SystemExit(f"Unexpected formatter invocation in {name}: {result.stdout}")
            if batch:
                samples[name].append(elapsed)

    for name, times in samples.items():
        print(f"{name}: median {median(times):.3f} s", [round(t, 3) for t in times])
