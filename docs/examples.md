[KOVAN](../README.md) / [First install](getting-started.md) / [Keyboard](keyboard.md) / [JSON fields](json-api.md) · [Türkçe](tr/examples.md)

# Three ways to try KOVAN

**Start with the 31-second [video](media/kovan-tour.mp4)** or open the [interactive walkthrough](index.html#film) from a checkout. All three panes in the recording come from KOVAN’s own offline demo. No model account, real customer session or remote workstation appears.

[English captions](media/kovan-en.vtt) · [Animated preview](media/sidebar.gif)

## Take the tour offline

To keep the player, both caption tracks, the task animation and the three comparison views together, run this from a checkout with Python 3.10 or later.

```sh
python3 scripts/build-tour.py
```

Open `target/KOVAN-Desktop-Tour.html` in a browser. The file works offline. Links to the longer guides open GitHub when you choose them. The exporter uses only the Python standard library and leaves an existing file untouched. Rename a previous export to keep it before building a new one.

## 1. Catch the pending question

Run `kovan demo` from a regular terminal after [building the pair](getting-started.md#build-a-matching-pair). Start from a fresh demo session. If you previously detached from this example, it may open at a different step.

| Time | Action | What to look for |
| --- | --- | --- |
| 00:00 | Look at the left column | The demo has three windows and one status list. |
| 00:03 | Read the design pane | The sample Claude session is blocked on the label choice. |
| 00:07 | Press **Enter** in the example | The sample changes to working. In a real agent pane Enter belongs to that agent. |
| 00:10 | Press **Tab**, then type `/api` | Only the matching test pane remains in the sidebar. |
| 00:14 | Press **Enter** once | Focus moves to the test pane. |
| 00:18 | Press **Enter** in the sample | The example reports 12 passed. This number belongs to the demo scenario. |
| 00:22 | Inspect the task board in a second terminal | The illustrated board shows one doing and two done. |
| 00:27 | Return to the example and press **q** | The example closes. In the sidebar, **q** closes the sidebar only. |

The video uses selected terminal frames from the Linux 0.9.0-alpha.2 demo. The highlights, timings and closing board graphic are editorial. The board uses the actual command output after setting a short task title. The video is silent. Use the player’s caption selector for English or Turkish.

## 2. Read the same workspace from another shell

Keep the demo open. Run the following in a second shell with `kovan` and `jq` on PATH. These commands read metadata without moving focus.

```sh
kovan -L kovan-demo -t demo list |
  jq -r '.[] | [.id, .name, .state] | @tsv'
kovan -L kovan-demo -t demo inbox --json |
  jq '{complete, items: [.items[] | {id, state}]}'
kovan -L kovan-demo -t demo board --print
```

Use the actual ID when waiting for a result. To wait for the test pane without hard-coding its number, run

```sh
pane=$(kovan -L kovan-demo -t demo list |
  jq -er '.[] | select(.name == "api-tests") | .id')
kovan -L kovan-demo -t demo wait "$pane" --until done,blocked --timeout-ms 15000 --json
```

A match exits with 0. A timeout exits with 124. If the example is still working, return to its pane and press **Enter** during the wait. Inspect the JSON before taking another action. A terminal status alone cannot verify the work.

## 3. Watch a real handoff receipt

Run the [example script](../examples/first-tour.sh) from the checkout after `make`. It needs Bash and jq. It starts its own private demo, discovers the pane IDs and uses a separate journal, so it can run alongside the first example.

```sh
bash examples/first-tour.sh
```

The script requests a review of the sidebar labels and checks these transitions.

1. A pending record exists in the receiving inbox.
2. A local operator accepts the title. The script exercises the acceptance step in the disposable session.
3. The destination shows the new title. The source retains its copy. Neither terminal receives a model prompt.

On exit the script closes its private demo session and leaves its small temporary folder at the printed path for inspection. An accepted title is a handoff. To track actual work, explore the [six-step animation](index.html#journey), then read the [Flow guide](flow.md) for eligibility, start receipts, questions and review.

## Choose a workspace by task

Use the [comparison explorer](compare.html) and select **Remote work** or **Team review**. Deselect any check that does not matter to you. The numerator and the denominator update together. The [evidence guide](competition.md) explains which features need optional software and which checks have been tested on physical computers.
