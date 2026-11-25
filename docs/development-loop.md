# Development loop

[Contributing](contributing.md) / Development loop

Use one pinned `nix develop` shell per task. Keep Cargo targets and dependency
caches local; do not duplicate target directories. Serialize Cargo and Nix builds,
with at most two Cargo jobs. Wait for completion before editing build inputs.

Choose acceptance behavior, owning files and sufficient checks before coding.
Finish coherent edit batches. Run affected tests once, then broaden or repeat only
for new changes, failures or unresolved concerns. Build examples together before
running several terminal workflows; avoid compiling the same binary per workflow.
Record build time separately from test time. Full validation remains `just check`.

Read bounded source ranges and print concise results or failure tails. Never
weaken correctness/security checks to improve timing. Stop only processes started
for this task. Tests use synthetic data, disposable state and unused ports.

`just build-measure` builds only the measurement and layout examples. Reuse them
with `just measure` for bounded local parse/resolve/render and idle/reload evidence;
see [workloads and baselines](measurements.md). Measurements do not run during
ordinary unit tests and are not a replacement for behavior checks.
