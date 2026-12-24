[KOVAN](../README.md) / [Documentation](../README.md#documentation)

# Verify a candidate

Use a disposable checkout and local examples. Keep credentials and private work out of screenshots. Record the commit, binary paths, terminal version, operating system and viewport. Test the copy you intend to distribute.

## Automated checks

```sh
git rev-parse HEAD
cargo fetch --locked
make check
make test
./target/release/kovan --version
./target/core/tmux -V
git diff --exit-code --stat
```

After the initial dependency fetch the Make targets use local inputs. An existing Cargo cache can skip that fetch. Tests also use Bash, Git, jq, Python 3, Clippy and rustfmt. If you set CARGO_TARGET_DIR, adjust the binary paths accordingly.

| Target | What it exercises |
| --- | --- |
| `make core` | Compile the shipped tmux source in its own build directory |
| `make test` | Run Rust tests and the integration scripts using the debug binary |
| `make check-core` | Run Rust tests and integration scripts with a release CLI |
| `make check` | Check formatting and Clippy, then run check-core |
| `make check-docs` | Check local guide links in both languages, coverage totals, the offline comparison data, and the [knowledge graph](wiki/README.md) against the program. After a change of a command, setting, module or test run `python3 scripts/docs-graph.py` and commit what it writes |

Build the core first if invoking Cargo tests directly. If your branch includes the [source replay change](https://github.com/umitkacar/kovan-z/pull/1), run `TMUX_ARCHIVE=/path/to/tmux-3.8a.tar.gz make check` to test against that exact release tarball. A green documentation check alone does not verify a live installation.

## Computer Use walkthrough

Use the GUI in a fresh terminal. When sharing a display, agree on a single person controlling input at a time. Mark each row pass, fail or not run. Record what you saw, including the first unexpected action.

| Action | Expected observation |
| --- | --- |
| Launch `kovan demo` | Three examples, no provider login |
| Press Enter in the first example | Its status changes and other examples remain visible |
| Tab, then **n** | Attention filter changes the visible set |
| Clear filters, type **/api**, Enter once | The test example receives focus |
| Click a different example | Active pane follows the click |
| Open and dismiss help in the sidebar | Focus and selection remain understandable |
| Enlarge, shrink and reset the font | Text changes without changing a global profile |
| Run `kovan -L kovan-demo -t demo board --print` in a second shell | The same example panes are represented |
| Open Home and select **p** on a disposable shell | Preview stays read-only |
| Use `desk --interactive` with two disposable shells | Type harmless sample text, switch and return. Only the intended shell receives it |
| Reduce the window width and widen it | Navigation remains usable. Record the direct-attach fallback for narrow windows |
| Detach the view and reconnect | The original shell processes remain available |
| Open the HTML tour and comparison locally | Search, filters and reset work without network access |

## Workflow and recovery

[Workflow scenarios](../tests/workflow.sh) create their own tmux servers and exercise waits, timeout handling, exact session names, journal storage, concurrent acceptance, offline recovery, malformed history and HTML escaping. [Demo checks](../tests/demo.py) exercise interactive examples. [Desk checks](../tests/desk.sh) verify actual keyboard input paths. The [targeting regressions](../tests/targeting.rs) exercise session and window changes.

For an optional offline detector comparison, put a separate Herdr CLI on PATH, build the release binary and run `python3 tests/compare.py /absolute/path/to/a/new-directory` from the repository root. The script alternates fresh CLI processes over example screens. These measurements include command startup and different parsing paths. They do not predict live interactive performance.

## Multi-server checks

[Machine scenarios](../tests/machines.sh) use independent local servers with identical pane IDs. They exercise receipt deduplication, operator acceptance, typing isolation, a session change from another client, loss of one endpoint, reconnection and stale target rejection. [Installation checks](../tests/install.sh) use a disposable prefix with spaces and verify the matching core. Neither script establishes cross-host or macOS acceptance.

## Independent feedback

For each test, record the observable result before checking another reviewer's notes. Include one task that felt effortless, one step you would change and whether you would use the product daily. Separate missing functionality from a crash or focus defect. Include short reproduction steps for failures. Never include a raw journal or real agent transcript.

## Coordination acceptance

Run `make test` and `make check` with the bundled tmux. [Flow](flow.md) tests use a private server and an explicitly labeled example composer. They cover stale observations, paused workers, retries, concurrent starts, two-way questions and result review. To repeat the separate 100-pair [contention test](../tests/flow_race.py) after a release build, run

```sh
PATH="$PWD/target/core:$PATH" KOVAN_BIN="$PWD/target/release/kovan" python3 -IB tests/flow_race.py
```

The optional [two-computer test](network-test.md) requires dedicated disposable terminals. For the interactive Flow desk, open a task, check that the mail cursor stays unchanged, add an event from another shell, and verify the thread updates. Return with Esc, switch columns with Tab, resize to 39×9, quit with q and compare terminal settings before and after.

## Observer regression checks

[Read-only test](../tests/readonly.sh) verifies a detached server stays detached. With a normal client present, the preview must have both client flags, preserve the source dimensions before and after switching, ignore typed markers and refuse a second desk. [Flow tests](../tests/flow.sh) include an idle terminal with positive job count, stale activity and an explicit wait for unknown. Use a private test server for every input scenario.
