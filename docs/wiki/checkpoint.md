# Checkpoint and recovery

**Your layout saves itself, and you can bring it back when the server is lost.** Windows, panes, folders, titles and lanes come back. What ran in them does not.

## See it

Are my sessions saved, and if not, why?

```sh
kovan -L kovan checkpoints
```

```text
studio: saved, last change written 12 min ago
review: NOT SAVED: more than 64 windows, last change written 3 h ago
```

An age of hours is no fault: the file is only written when something has changed. The last row of the sidebar says **Not saved** by itself when a save fails.

## After a crash

Type `kovan start`, as always. When the last server is gone and its layout was kept, KOVAN asks first:

```text
The last "main" is not running any more. Its layout was kept: 3 windows, 7 panes, saved 2 min ago.

  Enter  bring it back
  n      begin empty
```

It asks only when that server is proven to have ended. Otherwise it names the command, when you leave the session, or at once with `--detach`:

```sh
kovan -L kovan recover-workspace auto-1a2b3c4d-1766000000-4242-main recovered
```

The second name is yours, and no session may have it yet.

## What comes back

| Comes back | Is gone |
| --- | --- |
| Windows and how they are divided | Programs that were running |
| The folder of each pane, or the nearest one above it that is left | What stood on the screen |
| Task titles and lanes | Unsaved text in an editor |
| Your own shell in each pane | The agent itself |

**Did an agent sit there?** Recovery names the pane and the line that opens the last conversation of that folder. You type it. KOVAN starts no agent by itself.

## Good to know

- **Who saves?** The first sidebar of each session, at most every 30 seconds. No sidebar, no save.
- **By hand.** `kovan -L kovan -t main save-workspace before-review` keeps a layout under a name of your own. A checkpoint of yours is never cleaned away.
- **Nothing is lost by trying.** When a folder is missing or a shell ends at once, the checkpoint stays.
- **Switch it off** with `KOVAN_CHECKPOINTS=off` before you open a sidebar.
- **It is private.** The files are readable by you alone and never leave the computer. They hold folders and titles, so look before you share one.

To move a live agent, or to give its work to another, see [Handoff](handoff.md).

<!-- made by scripts/docs-graph.py -->

## Near it

- It keeps: [Server and session](server.md). The tmux server that owns your terminals. They live on when the window closes.
- It keeps: [Task board](board.md). A title and a lane for each pane, apart from what its agent does right now.

| | |
| --- | --- |
| **Commands** | [`kovan save-workspace`](../cli.md) · [`kovan recover-workspace`](../cli.md) · [`kovan checkpoints`](../cli.md) · [`kovan kept`](../cli.md) |
| **Settings** | [`KOVAN_CHECKPOINTS`](../settings.md) |
| **Pane options** | [`@kovan-unsaved`](../settings.md#pane-options) |
| **Go deeper** | [Start a task and recover a workspace](../workspace-recovery.md) |
| **In the code** | [`src/mux/workspace.rs`](../../src/mux/workspace.rs) · [`src/mux/workspace/agents.rs`](../../src/mux/workspace/agents.rs) · [`src/mux/workspace/data.rs`](../../src/mux/workspace/data.rs) · [`src/mux/workspace/last.rs`](../../src/mux/workspace/last.rs) · [`src/mux/workspace/made.rs`](../../src/mux/workspace/made.rs) |
| **Proved by** | [`last_layout.py`](../../tests/last_layout.py) · [`auto_checkpoint.sh`](../../tests/auto_checkpoint.sh) · [`workspace.sh`](../../tests/workspace.sh) · [`checkpoints.rs`](../../tests/checkpoints.rs) · [`cut_save.sh`](../../tests/cut_save.sh) · [`resume_offer.sh`](../../tests/resume_offer.sh) · [`kept.sh`](../../tests/kept.sh) · [`unsaved.sh`](../../tests/unsaved.sh) |

[Map of KOVAN](README.md)

<!-- end -->
