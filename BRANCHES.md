# Branch policy

Each private repository has its own stable main and permanent integration branch. Start feature/* branches from integration. Use release/* only when a separate release candidate is useful. Keep historical branches until explicitly retired.

Run GitHub Actions on integration for Windows, macOS, Linux, WebAssembly, iOS and Android. Require a successful complete matrix for the candidate and check any additional Developer workflow. Use Developer artifacts for human review. Obtain human approval for behavioral changes. Promote the tested tree to main without rewriting history. Verify the promotion audit and synchronize integration before further work. Publication needs a separate decision.

The promotion audit checks a pull request into main and checks again on push. A failed audit requires investigation. The audit alone cannot block a direct push. GitHub reports that private branch protection is unavailable on this account.

Use only checksum-pinned packages and public interfaces across repositories. Keep rendering in Graphics, scheduling and local export in the host, and application policy in each core. Keep the recorder producer-independent. Exclude diagnostic libraries, traces, timers, buffers, callbacks, exports and recording UI at compile time in Commercial builds. Never distribute a Developer binary as Commercial.
