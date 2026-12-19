# Reproduce project checks

<details>
<summary>Contents</summary>

- [Choose a suite](#choose-a-suite)
- [Investigate a failure](#investigate-a-failure)
- [Review an exact candidate privately](#review-an-exact-candidate-privately)

</details>

## Choose a suite

The [workflow](../.github/workflows/checks.yml) calls [the same script](../tools/ci.sh)
for pull requests to `main`, pushes to `main` and manual checks. Use a clean,
trusted checkout with Git and Nix flakes. From the repository root, run one
suite at a time. Inside the development shell, use just the final
`bash tools/ci.sh …` part.

```sh
nix develop --no-update-lock-file --no-write-lock-file --command bash tools/ci.sh rust
nix develop --no-update-lock-file --no-write-lock-file --command bash tools/ci.sh terminal
nix develop --no-update-lock-file --no-write-lock-file --command bash tools/ci.sh advisories
nix develop --no-update-lock-file --no-write-lock-file --command bash tools/ci.sh packages
```

| Suite | What it exercises |
| --- | --- |
| `rust` | Rust 1.90 formatting, strict Clippy and Rustdoc, workspace and tooling tests, Markdown links and standalone Rust snippets, core feature combinations, isolated graphics layers, named examples and separate consumer builds. |
| `terminal` | Prebuilt demos, themes, the starter, CLI, LSP, Neovim, documentation views and [terminal journeys](testing.md). |
| `advisories` | The [exception deadline](dependencies.md) and a live RustSec database check with the locked dependency graph. |
| `packages` | Native Nix tests, installed contents, license files and interaction with all five packaged demos. |
| `stable` | Locked workspace tests with current stable Rust, independently of the pinned shell. |

For the stable check, use a clean environment with rustup, Git, and a POSIX shell.
Use a separate Cargo target directory when changing compilers.

```sh
rustup toolchain install stable --profile minimal --no-self-update
rustup run stable bash tools/ci.sh stable
```

The terminal suite runs on Ubuntu and Apple silicon macOS. The Nix package
check runs on Apple silicon macOS. The other jobs run on Ubuntu.
A job definition alone does not establish [platform support](releases.md).

## Investigate a failure

Start with the failing suite, test name, compiler and source revision.
See the [terminal guide](testing.md) to rerun one view. A changed terminal
image needs human inspection. Generate [screenshots](assets/README.md)
only on request and outside the checkout. Finish with a clean
`git status --porcelain`. CI uses disposable runners, two build jobs and
two Rust test threads. Jobs time out and superseded runs are canceled.

Checks use read-only repository access, immutable action revisions and
synthetic fixtures. The [title check](commits.md) reads its validator from
the base revision. Project tests run contributor code. Keep write tokens,
signing keys, deployment credentials and shared caches out of these jobs.
No job uploads captures, publishes artifacts or changes repository settings.

## Review an exact candidate privately

CI tests [the scanner](../tools/checks/src/privacy.rs) with fictional markers.
Build it in a trusted checkout with the pinned toolchain.
Use a full, isolated local repository containing only approved refs.
Pass every ref with its full object ID, including unpeeled annotated tags.
Use a separate directory of regular files for each extracted archive. Keep
a private UTF-8 file of literal terms, one per line, outside every input.
The file must be at most 64 KiB. The scanner checks UTF-8 and UTF-16
bytes ignoring ASCII case. It prints counts and omits matching strings.

```sh
cargo build --locked -p myr-checks &&
  "${CARGO_TARGET_DIR:-target}/debug/myr-checks" privacy --repo "$snapshot" \
  --ref "refs/heads/main=$approved_commit" \
  --rules "$private_rules" --artifact "$extracted_source"
```

Repeat `--ref` and `--artifact` as needed. Exit 1 means review hits.
Exit 2 means the scan was incomplete. Exit 0 covers only those literals.
Also review credentials, images, generated content and the hosting account.
If a credential is exposed, revoke it and verify replacement independently
of any history change. Record decisions privately without copying secrets.
