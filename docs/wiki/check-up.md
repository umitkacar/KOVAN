# Check-up and language

**Is everything there that KOVAN needs?** One command looks, and says what to do when something is missing.

## See it

```sh
kovan doctor
kovan doctor --smoke
```

The first looks at the installation: the tmux that belongs to it, whether `kovan` in your shell is this installation, the terminal, and tools that are only needed for some commands. The second also starts a session of its own, reads it and ends it. Your sessions are not touched.

| Word | What it means |
| --- | --- |
| `pass` | It is there |
| `info`, `optional` | Good to know. KOVAN works without it |
| `fail` | It is needed. The line below says what to do |

For a script: `kovan doctor --json` has `"ready": true`, and the exit code is 1 when something fails.

## English and Turkish

KOVAN speaks the language of your system when that is Turkish, otherwise English. To choose:

```sh
KOVAN_LANGUAGE=tr kovan
```

`kovan doctor` itself answers in English only. JSON, the names of states and what goes to other programs are the same in both. So a script does not break when somebody changes the language.

## Which one do I have?

`kovan --version` prints the number, and for a release the commit that it was built from. A new version is installed beside the old one, and open sessions go on. [Update](../install.md)

## What it does not do

- **It repairs nothing.** It names the step, and you take it.
- **It asks no network** and sends nothing.
- **It does not try your agents.** Whether Claude Code or Codex is signed in, only they know.
- **It does not find every fault.** For a message on the screen there is [Troubleshooting](../troubleshooting.md).

<!-- made by scripts/docs-graph.py -->

## Near it

- It reads: [Server and session](server.md). The tmux server that owns your terminals. They live on when the window closes.

| | |
| --- | --- |
| **Commands** | [`kovan doctor`](../cli.md) |
| **Settings** | [`KOVAN_LANGUAGE`](../settings.md) · [`KOVAN_PREFIX`](../settings.md) · [`KOVAN_ARCHIVE_DIR`](../settings.md) |
| **Go deeper** | [Install KOVAN](../install.md) · [Troubleshooting](../troubleshooting.md) · [Native distribution](../distribution.md) |
| **In the code** | [`src/doctor.rs`](../../src/doctor.rs) · [`src/i18n.rs`](../../src/i18n.rs) |
| **Proved by** | [`doctor.sh`](../../tests/doctor.sh) · [`doctor-path.sh`](../../tests/doctor-path.sh) · [`install.sh`](../../tests/install.sh) · [`smoke.sh`](../../tests/smoke.sh) · [`subcommand_help.rs`](../../tests/subcommand_help.rs) |

[Map of KOVAN](README.md)

<!-- end -->
