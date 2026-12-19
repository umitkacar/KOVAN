[KOVAN](../README.md) / [CLI reference](cli.md)

# Start a task and recover a workspace

## Preview a task

Run this from a regular terminal outside tmux. The first example uses a local shell and costs no model tokens.

```sh
kovan launch shell "$PWD" "Review the sidebar"
```

Check the program, directory and title. Press **Enter** once to launch or type **q** and press **Enter** to cancel. A new session on the personal `kovan` server opens with a sidebar. The shell example uses the task as a label and never executes the text. Detach with **Ctrl-b d**. To start a real provider, install and authenticate its CLI first, then choose one of the following commands.

```sh
kovan launch codex "$PWD" "Review the failing tests and explain the first failure"
kovan launch claude "$PWD" "Summarize the changes in this directory"
```

Claude and Codex receive the task as an initial prompt. They may use credits and can act under their existing permissions. Use a trusted directory and executable. Task text can appear in shell history, process arguments and tmux metadata. Keep secrets out. The limit is 120 printable characters. Leading dashes and trailing semicolons are rejected.

If a live Claude or Codex pane on the personal server is open in the chosen folder, in a folder inside it or in a folder that contains it, the preview names it with a warning: two agents in one folder can overwrite each other's files. Panes started by `kovan launch` carry `@kovan-agent`, so they are recognised whatever process name the agent shows. Enter still launches; q then Enter cancels.

The creation message confirms a new pane. Check the terminal for login, trust and approval prompts. Creation alone cannot confirm that an agent started work. If attachment fails, check Home before retrying. Running the command again creates a separate session.

## Checkpoint a workspace

On a personal server, save the current layout **before** losing the session. The following example uses a fresh session name and a unique checkpoint label.

```sh
kovan -L kovan start --detach studio
kovan -L kovan -t studio save-workspace before-review
```

KOVAN stores a private JSON file under `$XDG_STATE_HOME/kovan`, falling back to `~/.local/state/kovan`. It stores directory paths, window names and indices, pane layout and selection, sidebar presence, task labels and manual lanes. The file is plaintext. A save refuses to overwrite an existing checkpoint. Use a new name after changing the layout. There is no automatic background snapshot.

## Recover after losing a server

```sh
kovan -L kovan recover-workspace before-review recovered
kovan -L kovan -t recovered list
kovan -L kovan start recovered
```

Recovery first creates a detached session. Choose a new session name. Use the same account and ensure every saved directory still exists. Recovery creates fresh interactive shells. Reopen agents yourself. Running processes, unsaved editor content, model conversations and scrollback cannot be recovered from this file. Attaching a terminal with a different size can resize the layout. If recovery stops part way through, inspect the named session before trying another name.

The checkpoint format targets the bundled tmux 3.8a layout. Use at most 64 windows and 32 work panes per window with one optional leftmost sidebar. The file limit is 4 MiB. The current tests cover tiled panes. Floating panes and linked windows have no fidelity guarantee.

For an individual handoff, use `kovan restore ID %PANE` instead. See the [workspace test](../tests/workspace.sh) and [launch test](../tests/launch.sh) for the isolated acceptance scenarios.
