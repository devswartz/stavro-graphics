# Stavro Graphics working agreement

Start with [status](STATUS.md) and [active task](development/CURRENT_TASK.md). Check the branch, both diffs, verified private origin, last commit and pending runs before resuming. Keep [backlog](development/BACKLOG.md), [results](development/TEST_RESULTS.md), [blockers](development/KNOWN_ISSUES.md) and [decisions](docs/DECISIONS.md) current. Checkpoint on a review branch before waits. Preserve unrelated edits.

The SDK owns portable drawing, resource lifetimes and graphics adapters. Keep the portable crate safe. Keep all native interop in an audited boundary. The host supplies a destination. A View borrows a Painter for one pass and releases it before presentation.

Follow the [specification](docs/DIRECTIVE.md). Scott superseded workstation builds with concurrent GitHub Actions builds for all four targets. Keep the current GitHub budget unchanged. No paid upgrades, external publication, outside collaborators, imports or forks. Work in one coding session. Use only scott1717/stavro-graphics for writes in this checkout.

Keep the SDK checkout, build caches, private symbols and source dependencies out of the Lab. If a contract is missing, write a failing public case, fix the SDK, test and publish it, then update the pin. Do not add a host workaround. Record any breaking change. Promote only after all four targets pass the same candidate, regression suite and applicable physical checks. Record failures, skips and missing evidence honestly. Scott authorized M2 engineering while M0.17 and M1.05 remain open for manual verification. Keep all M0 and M1 regressions mandatory. Defer acceptance and M3 until the required evidence is in.
