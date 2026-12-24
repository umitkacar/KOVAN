# Review

**Read what an agent has changed before anybody else does.** In the terminal, without a browser, and nothing goes out by accident.

## See it

```sh
kovan review
kovan review --staged
kovan review --pr 17
```

The first shows what has changed and is not staged yet, the second what is staged, the third a pull request on GitHub, with your own `gh`. In a pipe it prints plain text.

## From a branch to a pull request

```sh
kovan review --open
```

1. The branch has to be on GitHub already. KOVAN pushes nothing.
2. You read GitHub's own difference.
3. Everything that goes out stands on the screen: where to, who can read it, the title, the text, the files.
4. You type `yes`. Anything else opens nothing.

## The answers, back to the agent

An agent that has opened a request can wait for the comments itself:

```sh
kovan review --pr 17 --comments --wait
```

It ends when something new was written, or when the request is merged or closed. KOVAN looks every 45 seconds. Only people who may write to the repository end the waiting, unless you add `--everybody`. After an hour it gives up; `--timeout-ms` changes that.

## What it does not do

- **It merges nothing and approves nothing.** That stays on GitHub, with you.
- **It is no lock.** An agent that has `gh` can open a request without it.
- **It does not show files that Git does not know yet.** `git status` names them.
- **It does not look into a submodule.** It shows the commit that is recorded for it. For the changes in there, run `kovan review` in the submodule.
- **A comment is not your word.** Each line from outside begins with `| `, so that an agent does not take it for an order of yours.

`kovan browse` opens a page beside the terminal, on Linux only. Keys and signs are in the [terminal guide](../terminal-guide.md#review-code-and-pull-requests).

<!-- made by scripts/docs-graph.py -->

## Near it

- It waits for: [Attention](attention.md). Who needs you now, in one list, and a command that waits until it is so.
- Leads to it: [Flow](flow.md). A queue of tasks for many agents: given, seen, accepted, started, asked, handed in.

| | |
| --- | --- |
| **Commands** | [`kovan review`](../cli.md#review) · [`kovan browse`](../cli.md#browse) |
| **Go deeper** | [Terminal guide](../terminal-guide.md) |
| **In the code** | [`src/review.rs`](../../src/review.rs) · [`src/review/open.rs`](../../src/review/open.rs) · [`src/review/comments.rs`](../../src/review/comments.rs) · [`src/review/github.rs`](../../src/review/github.rs) · [`src/tools.rs`](../../src/tools.rs) · [`src/account.rs`](../../src/account.rs) · [`src/browser.py`](../../src/browser.py) |
| **Proved by** | [`review.rs`](../../tests/review.rs) · [`programs_outside.rs`](../../tests/programs_outside.rs) · [`review_open.py`](../../tests/review_open.py) |

[Map of KOVAN](README.md)

<!-- end -->
