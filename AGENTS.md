# Stavro Graphics working agreement

Start with [status](STATUS.md) and [active task](development/CURRENT_TASK.md). Check the branch, both diffs, verified private origin, last commit and pending runs before resuming. Keep [backlog](development/BACKLOG.md), [results](development/TEST_RESULTS.md), [blockers](development/KNOWN_ISSUES.md) and [decisions](docs/DECISIONS.md) current. Checkpoint on a review branch before waits. Preserve unrelated edits.

The SDK owns portable drawing, resource lifetimes and graphics adapters. Keep the portable crate safe. Keep all native interop in an audited boundary. The host supplies a destination. A View borrows a Painter for one pass and releases it before presentation.

Follow the [specification](docs/DIRECTIVE.md). Scott superseded workstation builds with concurrent GitHub Actions builds for all four targets. Keep the current GitHub budget unchanged. No paid upgrades, external publication, outside collaborators, imports or forks. Work in one coding session. Use only scott1717/stavro-graphics for writes in this checkout.

Keep the SDK checkout, build caches, private symbols and source dependencies out of the Lab. If a contract is missing, write a failing public case, fix the SDK, test and publish it, then update the pin. Do not add a host workaround. Record any breaking change. Promote only after all four targets pass the same candidate, regression suite and applicable physical checks. Record failures, skips and missing evidence honestly. Scott approved M0 through M9.5 on all four platforms. Preserve these regressions and outstanding device checks. Scott authorized M10 via GitHub Actions on all four targets. Keep M11 queued.

Scott requires host-owned scheduling. The SDK must never start an application loop, wait for input, install a frame timer or own presentation. Support both a continuous game loop and a host that sleeps until input or a scheduled update. Keep SDK context operations on their owner thread.

## Commercial build invariant

Commercial builds must compile out all diagnostic recording, detailed stage timers, timestamp queries, formatting, storage, callbacks and diagnostic exports. No runtime checks, extra dependencies, diagnostic headers or recording UI may remain. Retain the production ABI and ordinary operational counters. Use an explicit opt-in feature for optimized diagnostic variants, disabled at runtime by default. Check commercial binaries and packages in CI. Never promote a diagnostic artifact to a commercial channel. Only the host writes diagnostic files. Preserve private package boundaries and exclude document text and personal input from traces.

## M11.66 and later

Follow [the branch policy](BRANCHES.md) for all six platforms. Promote only the tested integration tree after applicable acceptance. Keep main stable and releases separate. Earlier milestone instructions are historical.
