//! What belongs to one session of an agent and to nobody else. Claude Code and Codex give names of their session to the programs
//! that they start. KOVAN is such a program when an agent runs it, and tmux gives the surroundings of whoever began a server to
//! every pane that is opened in it later. A new agent begins with a session of its own. Names are looked at here, never a value.
use std::env;

/// Taken away by name and not by the beginning of a name: `CLAUDE_CODE_EFFORT_LEVEL`, `CLAUDE_CONFIG_DIR`, `CODEX_HOME` and
/// others are settings of the person, and `CODEX_SANDBOX` says what is true for whoever is started from there.
pub(crate) const NAMES: &[&str] = &[
    "AI_AGENT",
    "CLAUDECODE",
    "CLAUDE_BG_CLAIM_AUTH",
    "CLAUDE_BG_PTY_AUTH",
    "CLAUDE_BG_RV_AUTH",
    "CLAUDE_BG_SESSION_CREDENTIAL",
    "CLAUDE_CODE_BRIDGE_SESSION_ID",
    "CLAUDE_CODE_CHILD_NOTES_DIR",
    "CLAUDE_CODE_CHILD_SESSION",
    "CLAUDE_CODE_CLOUD_SESSION_ID",
    "CLAUDE_CODE_ENTRYPOINT",
    "CLAUDE_CODE_EXECPATH",
    "CLAUDE_CODE_HOST_SESSION_ID",
    "CLAUDE_CODE_MESSAGING_SOCKET",
    "CLAUDE_CODE_MESSAGING_TOKEN",
    "CLAUDE_CODE_REMOTE_SESSION_ID",
    "CLAUDE_CODE_SESSION_ACCESS_TOKEN",
    "CLAUDE_CODE_SESSION_ATTENDED",
    "CLAUDE_CODE_SESSION_ID",
    "CLAUDE_CODE_SESSION_IDENTITY_TOKEN",
    "CLAUDE_EFFORT",
    "CLAUDE_ENV_FILE",
    "CLAUDE_PID",
    "CLAUDE_PROJECT_DIR",
    "CODEX_CI",
    "CODEX_PERMISSION_PROFILE",
    "CODEX_SESSION_ID",
    "CODEX_THREAD_ID",
    "CODEX_TOOL_CALL_ID",
    "CODEX_VERSION",
];

/// The person's own, though they sound like the others.
const OF_THE_PERSON: &[&str] = &[
    "CLAUDE_CODE_OAUTH_REFRESH_TOKEN",
    "CLAUDE_CODE_OAUTH_TOKEN",
    "CODEX_ACCESS_TOKEN",
];

/// A name that ends like this is said by the check-up. One too many costs nothing there.
const ENDS: &[&str] = &[
    "_AUTH",
    "_CREDENTIAL",
    "_CREDS_FILE",
    "_DESCRIPTOR",
    "_SESSION_ID",
    "_SESSION_UUID",
    "_SOCKET",
    "_THREAD_ID",
    "_TOKEN",
    "_TOKENS_PATH",
    "_TOKEN_FILE",
];

/// The commands of tmux that begin a program.
const BEGIN: &[&str] = &[
    "new-session",
    "new-window",
    "respawn-pane",
    "respawn-window",
    "split-window",
];

/// The first thing that KOVAN does, before it has a second thread: whatever it starts from now on does not have them.
pub(crate) fn leave_behind() {
    for name in NAMES {
        env::remove_var(name);
    }
}

/// `args` for tmux. A server that stands already may have been begun by an agent, so the names go out of its surroundings
/// right before a program begins there. tmux does both in one command, and a name that is not there is no error. The command
/// can stand inside an argument: the sidebar comes with `if-shell`.
pub(crate) fn without<'a>(args: &[&'a str]) -> Vec<&'a str> {
    let mut words = args.iter().flat_map(|arg| arg.split_whitespace());
    if !words.any(|word| BEGIN.contains(&word)) {
        return args.to_vec();
    }
    let mut at = 0;
    while let Some(flag) = args.get(at).filter(|arg| arg.starts_with('-')) {
        at += if *flag == "-f" { 2 } else { 1 };
    }
    let (flags, command) = args.split_at(at.min(args.len()));
    let clean = NAMES
        .iter()
        .flat_map(|name| ["set-environment", "-gu", name, ";"]);
    flags
        .iter()
        .copied()
        .chain(clean)
        .chain(command.iter().copied())
        .collect()
}

/// Names that sound like those of a session and are not known here: a newer agent may have brought them.
pub(crate) fn unknown(names: impl Iterator<Item = String>) -> Vec<String> {
    let mut found: Vec<_> = names
        .filter(|name| name.starts_with("CLAUDE") || name.starts_with("CODEX"))
        .filter(|name| ENDS.iter().any(|end| name.ends_with(end)))
        .filter(|name| name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_'))
        .filter(|name| ![NAMES, OF_THE_PERSON].concat().contains(&name.as_str()))
        .collect();
    found.sort();
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_names_go_before_a_program_begins_and_nothing_else_changes() {
        let asked = ["-N", "list-panes", "-a"];
        assert_eq!(without(&asked), asked);
        for flags in [
            &[][..],
            &["-f", "/dev/null"],
            &["-N"],
            &["-N", "-f", "/dev/null"],
        ] {
            for verb in BEGIN {
                let args = [flags, &[verb, "-d"]].concat();
                let all = without(&args);
                assert!(
                    all.starts_with(flags) && all.ends_with(&[verb, "-d"]),
                    "{all:?}"
                );
                let clean = &all[flags.len()..all.len() - 2];
                assert_eq!(clean.len(), NAMES.len() * 4);
                for (four, name) in clean.chunks(4).zip(NAMES) {
                    assert_eq!(four, ["set-environment", "-gu", name, ";"]);
                }
            }
        }
        // Behind another command, too.
        let chain = ["set-option", "-g", "mouse", "on", ";", "split-window"];
        assert!(without(&chain).ends_with(&chain) && without(&chain).len() > chain.len());
        // And inside an argument.
        let inside = ["if-shell", "-F", "1", "split-window -bfh 'kovan sidebar'"];
        assert!(without(&inside).ends_with(&inside) && without(&inside).len() > inside.len());
    }

    #[test]
    fn a_new_name_of_a_session_is_seen_and_a_setting_is_not() {
        let said = |names: &[&str]| unknown(names.iter().map(|&n| n.to_owned()));
        assert_eq!(
            said(&["CODEX_NEW_THREAD_ID", "HOME", "CLAUDE_CODE_OTHER_TOKEN"]),
            ["CLAUDE_CODE_OTHER_TOKEN", "CODEX_NEW_THREAD_ID"]
        );
        for end in ENDS {
            assert_eq!(
                said(&[&format!("CLAUDE_OF_TOMORROW{end}")]).len(),
                1,
                "{end}"
            );
        }
        assert!(said(NAMES).is_empty() && said(OF_THE_PERSON).is_empty());
        assert!(said(&["CLAUDE_CODE_USE_BEDROCK", "CODEX_HOME", "GITHUB_TOKEN"]).is_empty());
    }
}
