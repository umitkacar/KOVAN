//! Interactive setup screens that cannot accept an ordinary task yet.
pub(super) fn blocked(agent: &str, screen: &str) -> Option<&'static str> {
    let mut rows = screen.lines().map(str::trim).filter(|s| !s.is_empty());
    match agent {
        "codex" if screen.contains("Sign in with ChatGPT") => {
            if !rows.next()?.starts_with("Welcome to Codex,")
                || rows.next_back()? != "Press enter to continue"
            {
                return None;
            }
            let mut chat = false;
            let mut device = false;
            let mut selected = false;
            for row in rows {
                let item = row.trim_start_matches(['>', '›']).trim_start();
                if matches!(
                    item,
                    "1. Sign in with ChatGPT"
                        | "2. Sign in with Device Code"
                        | "3. Sign in another way"
                ) {
                    selected |= item != row;
                    chat |= item.starts_with("1.");
                    device |= item.starts_with("2.");
                }
            }
            (chat && device && selected).then_some("codex_sign_in")
        }
        "claude" if screen.contains("run /theme") => {
            if !rows
                .next_back()?
                .contains("to navigate · enter to continue")
                || !rows.any(|s| s == "Let's get started.")
                || rows.next()? != "Choose the text style that looks best with your terminal"
                || rows.next()? != "To change this later, run /theme"
            {
                return None;
            }
            let options: Vec<_> = rows.take(7).collect();
            let selected = options.iter().any(|row| row.starts_with('❯'));
            let mode = |s: &str| {
                options
                    .iter()
                    .any(|row| row.trim_start_matches(['❯', '✔', ' ']) == s)
            };
            (selected
                && mode("Dark mode")
                && mode("Light mode")
                && mode("Light mode (ANSI colors only)"))
            .then_some("claude_theme_setup")
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::super::classify_with_progress;
    #[test]
    fn startup_needs_the_dialog_not_a_mention() {
        let codex = "Welcome to Codex, OpenAI's command-line coding agent\n> 1. Sign in with ChatGPT\n2. Sign in with Device Code\nPress enter to continue";
        let claude = "Let's get started.\nChoose the text style that looks best with your terminal\nTo change this later, run /theme\n❯ ✔ Auto (match terminal)\nDark mode\nLight mode\nLight mode (ANSI colors only)\n↑/↓ to navigate · enter to continue";
        for (name, screen, reason) in [
            ("codex", codex, "codex_sign_in"),
            ("claude", claude, "claude_theme_setup"),
        ] {
            assert_eq!(
                classify_with_progress(name, screen, "working", "4;3"),
                ("blocked".into(), reason.into())
            );
            assert_eq!(super::blocked(name, &screen.replace(['❯', '>'], "")), None);
            assert_eq!(
                super::blocked(name, &format!("{screen}\n> New prompt")),
                None
            );
        }
        assert_eq!(
            super::blocked("codex", &format!("{codex}\n› Ask Codex to do anything")),
            None
        );
        assert_eq!(
            super::blocked("claude", "To change this later, run /theme"),
            None
        );
    }
}
