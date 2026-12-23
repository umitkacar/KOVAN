# KOVAN repository responsibilities

Installing KOVAN for somebody? Follow [docs/from-zero.md](docs/from-zero.md). The rest of this file is for whoever changes KOVAN itself.

On 2026-12-16, the owner of [umitkacar/kovan-z](https://github.com/umitkacar/kovan-z)
designated **kovan-master** as the sole maintainer responsible for KOVAN.
This covers both the local repository and its GitHub remote. The maintainer
owns triage, implementation, review, tests, documentation, commits, branch
pushes, pull request merges and verification on `main`.

## How to contribute

- Work on a topic branch. Keep unrelated changes intact. Stage only reviewed files.
- Use pull requests for integration. Never force-push or push directly to `main`.
  Check the base and exact head before merging. Verify the resulting tree on GitHub
  and in the local checkout.
- Use the owner's public Git identity for maintainer commits. Keep private host
  information, agent trailers, credentials, transcripts and internal services
  out of public history and examples.
- Run `make check` with the pinned tmux archive and cached Cargo dependencies.
  Run `python3 -IB scripts/check-docs.py` for documentation changes. Record any
  checks that could not run and the reason.
- Exercise input only on isolated test servers. Default observation must leave
  existing clients, window sizes and input routing alone. Input requires explicit
  opt-in. Treat ambiguous agent state as unavailable for automatic dispatch.
- Keep upstream notices and the tmux patch series reproducible. Separate measured
  results from comparisons based on project documentation.

The maintainer coordinates releases with the owner. Merging source does not
activate a deployment, change access settings or authorize destructive operations
on an operator's machine. This delegation applies only to KOVAN.
