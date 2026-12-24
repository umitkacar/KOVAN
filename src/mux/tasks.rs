//! The board is a projection of the same session used by the sidebar.
//! Manual labels and lanes are stored as pane options, never as agent input.
use super::{parse_inventory, valid_id, Mux};
use crate::board::{self, Card};
use std::io::{self, IsTerminal};

fn automatic(state: &str) -> &'static str {
    match state {
        "working" => "doing",
        "blocked" | "down" => "review",
        "done" => "done",
        _ => "todo",
    }
}

fn manual(lane: &str) -> bool {
    matches!(lane, "todo" | "doing" | "review" | "done")
}

fn valid_task_title(task: &str) -> bool {
    super::journal::printable(task, 120) && !task.trim_end().ends_with(';')
}

impl Mux {
    fn cards(&self) -> io::Result<Vec<Card>> {
        self.list().map(|rows| {
            rows.into_iter()
                .map(|row| {
                    let lane = if manual(&row.lane) {
                        row.lane
                    } else {
                        automatic(&row.state).into()
                    };
                    let task = if row.task.is_empty() {
                        row.name.clone()
                    } else {
                        row.task
                    };
                    Card {
                        permission: crate::i18n::is_permission(&row.state, &row.detail),
                        id: row.id,
                        name: row.name,
                        window: row.window,
                        // The same word as in the sidebar and on the desk.
                        state: if row.agent.is_none() && row.state == "unknown" {
                            "shell".into()
                        } else {
                            super::home::activity::label(&row.state, row.activity.work_mode).into()
                        },
                        task,
                        lane,
                    }
                })
                .collect()
        })
    }

    fn write_field(&self, id: &str, key: &str, value: Option<&str>) -> io::Result<()> {
        if !valid_id(id, '%') {
            return Err(io::Error::other("use a pane ID such as %2"));
        }
        let snapshot = self.session_rows()?;
        let row = parse_inventory(&snapshot)?
            .into_iter()
            .find(|e| e.id == id && !e.dead)
            .ok_or_else(|| io::Error::other("live pane not found in this session"))?;
        let target = format!("{}:{}.{}", row.session, row.window, id);
        match value {
            Some(text) => self.query(&["set-option", "-p", "-t", &target, "--", key, text])?,
            None => self.query(&["set-option", "-pu", "-t", &target, key])?,
        };
        Ok(())
    }

    pub(super) fn task(&self, id: &str, task: &str) -> io::Result<()> {
        if !valid_task_title(task) {
            return Err(io::Error::other(
                "task titles require 1–120 printable characters and must not end in ';'",
            ));
        }
        self.write_field(id, "@kovan-task", Some(task.trim()))
    }

    pub(super) fn clear_task(&self, id: &str) -> io::Result<()> {
        self.write_field(id, "@kovan-task", None)
    }

    pub(super) fn lane(&self, id: &str, lane: &str) -> io::Result<()> {
        if !manual(lane) && lane != "auto" {
            return Err(io::Error::other("choose todo, doing, review, done or auto"));
        }
        self.write_field(id, "@kovan-lane", (lane != "auto").then_some(lane))
    }
    pub(super) fn board(&self, print: bool) -> io::Result<()> {
        if print || !io::stdout().is_terminal() || !io::stdin().is_terminal() {
            println!("{}", board::summary(&self.cards()?));
            return Ok(());
        }
        let reader = self.clone();
        board::run(
            move || reader.cards(),
            |id| self.focus(id),
            |id, lane| self.lane(id, lane),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn state_mapping_never_promotes_a_quiet_shell_to_done() {
        for state in ["idle", "unknown", "other"] {
            assert_eq!(automatic(state), "todo");
        }
        assert_eq!(automatic("blocked"), "review");
        assert_eq!(automatic("working"), "doing");
        assert!(manual("done"));
        assert!(!manual("auto"));
    }

    #[test]
    fn task_title_validation() {
        assert!(!valid_task_title("Review;"));
        assert!(!valid_task_title("Review;  "));
        assert!(valid_task_title("Review; then merge"));
        assert!(!valid_task_title("\u{202e}Review"));
        assert!(valid_task_title(&"a".repeat(120)));
        assert!(!valid_task_title(&"a".repeat(121)));
    }
}
