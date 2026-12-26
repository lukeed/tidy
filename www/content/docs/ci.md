---
title: Continuous integration
summary: Fail a build when something is not formatted, on GitHub Actions and elsewhere.
group: Usage
order: 5
---

`tidy check` is the CI command. It changes nothing, prints the paths that are not formatted, and exits 1 if there are any.

```sh
$ tidy check .
```

Exit codes matter here: `1` means something is unformatted, `2` means something failed: a file wouldn't parse, or an option was wrong. A step that treats any non-zero exit as "needs formatting" will mislabel a syntax error, so report them apart if you can.

## GitHub Actions

```yaml [.github/workflows/ci.yml]
name: ci

on: [push, pull_request]

jobs:
  format:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v5
      - uses: cargo-bins/cargo-binstall@main
      - run: cargo binstall --no-confirm tidy
      - run: tidy check .
```

cargo-binstall installs the prebuilt archive of the latest release, so nothing is compiled. Without a Rust toolchain, the install script does the same:

```yaml
- run: curl -fsSL https://tidy.lukeed.com | sh
- run: ~/.local/bin/tidy check .
```

## Speed

tidy uses every core by default. GitHub's standard Linux runner has four cores for a public repository and two for a private one. The [benchmarks](/docs/benchmarks/) check 12,071 files in 280 ms on the ten cores of an M1 Max.

If you want it to stay out of the way of other work on the runner, cap it:

```sh
$ tidy check . --threads 2
```

## Checking only what changed

On a large repository, checking the whole tree is still fast enough that filtering is rarely worth the complexity. If you want it anyway:

```sh
$ tidy check --changed=origin/main
```

`--changed` asks git which files differ from that ref, including ones you have not committed, and formats only those. See [CLI](/docs/cli/#only-what-git-says-changed).

## MSBuild

Copy `integrations/msbuild/Tidy.targets` from your tidy checkout into `eng/` and put the pinned tidy executable on `PATH`. Import the file in the repository's `Directory.Build.targets`:

```xml [Directory.Build.targets]
<Project>
  <PropertyGroup>
    <TidyEnabled>true</TidyEnabled>
  </PropertyGroup>
  <Import Project="eng/Tidy.targets" />
</Project>
```

`dotnet build` runs `tidy check` once per C# project across target frameworks, skipping design-time builds. It checks `.cs` files under the project directory except in `bin` and `obj`. A formatting difference or parse error fails the build.

Set `TidyPath` to use a specific executable. Pass `-p:TidyBypass=true` to skip the check or `-p:TidyCheck=false` to rewrite files before compiling.

If projects share or nest directories, skip the import and run one check at the repository root before building. This avoids repeated checks and concurrent writes.

```sh
$ tidy check . --include "*.cs" --exclude "**/{bin,obj}/**"
```

## Other services

tidy is one binary and one command, so it fits anywhere:

```yaml [.gitlab-ci.yml]
format:
  image: alpine:latest
  script:
    - apk add --no-cache curl
    - curl -fsSL https://tidy.lukeed.com | sh
    - ~/.local/bin/tidy check .
```

```sh [Docker]
RUN curl -fsSL https://tidy.lukeed.com | sh
```

The Linux builds are statically linked against musl, so they also run in a `scratch` or `distroless` image with nothing else in it.
