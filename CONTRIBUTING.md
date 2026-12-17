# Contributing to Hexx

Thanks for helping. Hexx is GPL-3.0-or-later, and contributions are accepted under the same licence.

## Sign off every commit (DCO)

We use the [Developer Certificate of Origin 1.1](https://developercertificate.org/) instead of a CLA. You keep the copyright on your work; signing off certifies that you have the right to submit it under the project's licence.

Add a sign-off line to each commit with `-s`:

```bash
git commit -s -m "Describe the change"
```

This adds `Signed-off-by: Your Name <you@example.com>`, which must match the commit's author. CI rejects pull requests with unsigned commits. To fix a branch, run `git rebase --signoff main` and force-push.

## How work is organised

- Work is planned in phases (see [EXECUTION_PLAN.md](EXECUTION_PLAN.md)), tracked as GitHub milestones and issues.
- One pull request does one thing, includes its tests, and says how to check it.
- Before opening a pull request, run:

  ```bash
  cargo fmt --all
  cargo clippy --workspace --all-targets -- -D warnings
  cargo test --workspace
  ```

- Adding a dependency? Its licence must be compatible with GPL-3.0-or-later. `cargo deny check` (install with `cargo install --locked cargo-deny`) tells you, and CI runs it too. A new licence goes in both `deny.toml` and `about.toml`.

## Test modules

Only commit `.xm` or `.mod` files whose licence allows redistribution, and record their source and licence in the corpus provenance file. Keep anything else in a local, untracked folder.

## Conduct

Everyone taking part is expected to follow the [Code of Conduct](CODE_OF_CONDUCT.md).
