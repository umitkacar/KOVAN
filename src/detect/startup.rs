//! Interactive setup screens that cannot accept an ordinary task yet.
const THEMES: [&str; 2] = ["Auto (match terminal)", "Dark mode"];
const THEME_ASKED: &str =
    "Choose the text style that looks best with your terminal To change this later, run /theme";
const THEME_MOVE: &str = "↑/↓ to navigate · ";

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
            let rows: Vec<_> = rows.collect();
            // A narrow pane wraps the heading and the last row, so words are compared and not rows.
            let begin = rows.iter().position(|row| *row == "Let's get started.")? + 1;
            let first = begin
                + rows[begin..]
                    .iter()
                    .position(|row| THEMES.contains(&row.trim_start_matches(['❯', '✔', ' '])))?;
            if rows[begin..first].join(" ") != THEME_ASKED {
                return None;
            }
            let rows = &rows[first..];
            let options = &rows[..rows.len().min(7)];
            let last = (1..=rows.len().min(3)).any(|n| {
                let words = rows[rows.len() - n..].join(" ");
                let words = words.strip_prefix(THEME_MOVE).unwrap_or(&words);
                words == "enter to continue"
                    || words
                        .strip_prefix("enter to continue · ctrl+t to ")
                        .is_some_and(|rest| {
                            matches!(rest, "disable highlighting" | "enable highlighting")
                        })
            });
            let selected = options.iter().any(|row| row.starts_with('❯'));
            let mode = |s: &str| {
                options
                    .iter()
                    .any(|row| row.trim_start_matches(['❯', '✔', ' ']) == s)
            };
            (last
                && selected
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
        // Claude Code 2.1.356 in a pane of 38 columns.
        let narrow = "Let's get started.\n Choose the text style that looks\n best with your terminal\n To change this later, run /theme\n ❯ ✔ Auto (match terminal)\n     Dark mode\n     Light mode\n     Dark mode (colorblind-friendly)\n     Light mode (colorblind-friendly)\n     Dark mode (ANSI colors only)\n     Light mode (ANSI colors only)\n ╌╌╌╌╌╌\n  1  function greet() {\n  3  }\n ╌╌╌╌╌╌\n enter to continue · ctrl+t to\n disable highlighting";
        assert_eq!(super::blocked("claude", narrow), Some("claude_theme_setup"));
        for other in [
            narrow.replace("best with", "well with"),
            narrow.replace("❯ ", ""),
            narrow.replace("Let's get started.", ""),
            narrow.replace(" enter to continue", " continue"),
            format!("{narrow}\n❯ Say hello"),
        ] {
            assert_eq!(super::blocked("claude", &other), None, "{other}");
        }
    }
}
