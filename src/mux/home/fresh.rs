//! `N` in Home: a new agent. Three questions, one after the other, in the last row: which agent, in which folder, with which
//! task. It starts nothing. The answers go to the preview of `kovan launch`, and Enter there is the start.
use crate::i18n::{fill, Lang, Msg};
use crossterm::event::KeyCode as K;
use std::{
    env,
    path::{Path, PathBuf},
};

const FOLDER_MAX: usize = 4096;
const TASK_MAX: usize = 120;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Step {
    Agent,
    Folder,
    Task,
}

pub(super) struct Fresh {
    agents: Vec<String>,
    choice: usize,
    folder: String,
    task: String,
    step: Step,
    /// What was typed as a folder is none, or as a task cannot be given.
    refused: bool,
}

/// What a key did to the questions.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Answer {
    Goes,
    Left,
    /// Agent, folder and task.
    Asked(String, String, String),
}

impl Fresh {
    /// `here` is where the person called KOVAN.
    pub(super) fn new(agents: Vec<String>, here: Option<PathBuf>) -> Self {
        let here = here.unwrap_or_default().to_string_lossy().into_owned();
        Self {
            agents,
            choice: 0,
            folder: short(&here),
            task: String::new(),
            step: Step::Agent,
            refused: false,
        }
    }

    pub(super) fn key(&mut self, code: K) -> Answer {
        let last = self.agents.len().saturating_sub(1);
        self.refused = false;
        match (self.step, code) {
            // One step back, and out of the first one.
            (Step::Agent, K::Esc) => return Answer::Left,
            (Step::Folder, K::Esc) => self.step = Step::Agent,
            (Step::Task, K::Esc) => self.step = Step::Folder,
            (Step::Agent, K::Right | K::Down | K::Tab | K::Char('l' | 'j')) => {
                self.choice = (self.choice + 1).min(last)
            }
            (Step::Agent, K::Left | K::Up | K::BackTab | K::Char('h' | 'k')) => {
                self.choice = self.choice.saturating_sub(1)
            }
            (Step::Agent, K::Enter) => self.step = Step::Folder,
            // Said here, and not after the task has been typed as well.
            (Step::Folder, K::Enter) => {
                if Path::new(&long(self.folder.trim())).is_dir() {
                    self.step = Step::Task
                } else {
                    self.refused = true
                }
            }
            (Step::Task, K::Enter) if !super::super::launch::takes(self.task.trim()) => {
                self.refused = !self.task.trim().is_empty()
            }
            (Step::Task, K::Enter) => {
                let agent = self.agents.get(self.choice).cloned().unwrap_or_default();
                return Answer::Asked(agent, long(self.folder.trim()), self.task.trim().to_owned());
            }
            (Step::Folder, code) => edit(&mut self.folder, code, FOLDER_MAX),
            (Step::Task, code) => edit(&mut self.task, code, TASK_MAX),
            _ => {}
        }
        Answer::Goes
    }

    /// The question that stands, with the end of what was typed in sight.
    pub(super) fn line(&self, lang: Lang, width: usize) -> String {
        let (text, typed) = match self.step {
            Step::Agent => {
                let names: Vec<String> = self
                    .agents
                    .iter()
                    .enumerate()
                    .map(|(i, name)| {
                        if i == self.choice {
                            format!("[{name}]")
                        } else {
                            format!(" {name} ")
                        }
                    })
                    .collect();
                return fill(Msg::HomeNewAgent.text(lang), &[&names.join(" ")]);
            }
            Step::Folder if self.refused => (Msg::HomeNoFolder.text(lang), &self.folder),
            Step::Folder => (Msg::HomeNewFolder.text(lang), &self.folder),
            Step::Task if self.refused => (Msg::HomeNoTask.text(lang), &self.task),
            Step::Task => (Msg::HomeNewTask.text(lang), &self.task),
        };
        let room = width.saturating_sub(text.chars().count() + 1).max(8);
        let skip = typed.chars().count().saturating_sub(room);
        let end: String = typed.chars().skip(skip).collect();
        fill(text, &[&end])
    }
}

fn edit(text: &mut String, code: K, most: usize) {
    match code {
        K::Char(c) if !c.is_control() && text.chars().count() < most => text.push(c),
        K::Backspace => {
            text.pop();
        }
        _ => {}
    }
}

fn home() -> Option<String> {
    env::var("HOME").ok().filter(|home| home.len() > 1)
}

/// As a person writes it: `~/work`.
fn short(path: &str) -> String {
    match home().and_then(|home| path.strip_prefix(&home).map(str::to_owned)) {
        Some(rest) if rest.is_empty() || rest.starts_with('/') => format!("~{rest}"),
        _ => path.to_owned(),
    }
}

fn long(path: &str) -> String {
    match (path.strip_prefix('~'), home()) {
        (Some(rest), Some(home)) if rest.is_empty() || rest.starts_with('/') => {
            format!("{home}{rest}")
        }
        _ => path.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn asked() -> Fresh {
        Fresh::new(vec!["claude".into(), "codex".into()], Some("/usr".into()))
    }
    fn typed(fresh: &mut Fresh, text: &str) {
        for c in text.chars() {
            assert_eq!(fresh.key(K::Char(c)), Answer::Goes);
        }
    }

    #[test]
    fn three_answers_and_nothing_before_the_last_one() {
        let mut fresh = asked();
        fresh.key(K::Right);
        fresh.key(K::Right); // stays at the last one
        assert_eq!(fresh.key(K::Enter), Answer::Goes);
        typed(&mut fresh, "/ön");
        fresh.key(K::Enter);
        assert!(fresh.line(Lang::En, 90).contains("No such folder /usr/ön"));
        for _ in 0..2 {
            fresh.key(K::Backspace);
        }
        assert!(!fresh.line(Lang::En, 90).contains("No such"));
        typed(&mut fresh, "bin");
        assert_eq!(fresh.key(K::Enter), Answer::Goes);
        assert_eq!(fresh.key(K::Enter), Answer::Goes, "no task, no start");
        typed(&mut fresh, "  Run the tests q?");
        assert_eq!(
            fresh.key(K::Enter),
            Answer::Asked("codex".into(), "/usr/bin".into(), "Run the tests q?".into())
        );
    }

    #[test]
    fn a_task_that_cannot_be_given_stays_in_the_line() {
        for (task, cure) in [
            ("Run the tests;", K::Backspace),
            ("- look at the logs", K::Esc),
        ] {
            let mut fresh = asked();
            fresh.key(K::Enter);
            fresh.key(K::Enter);
            typed(&mut fresh, task);
            assert_eq!(fresh.key(K::Enter), Answer::Goes, "{task}");
            for lang in [Lang::En, Lang::Tr] {
                let line = fresh.line(lang, 110);
                assert!(line.contains(task) && line.contains("';'"), "{line}");
            }
            fresh.key(cure);
            assert!(!fresh.line(Lang::En, 110).contains("';'"));
        }
    }

    #[test]
    fn escape_goes_one_step_back_and_keeps_what_was_typed() {
        let mut fresh = asked();
        fresh.key(K::Enter);
        fresh.key(K::Enter);
        typed(&mut fresh, "Mow");
        assert_eq!(fresh.key(K::Esc), Answer::Goes);
        assert!(fresh.line(Lang::En, 90).contains("/usr"));
        fresh.key(K::Enter);
        assert!(fresh.line(Lang::En, 90).contains("Mow"));
        for _ in 0..2 {
            assert_eq!(fresh.key(K::Esc), Answer::Goes);
        }
        assert_eq!(fresh.key(K::Esc), Answer::Left);
    }

    #[test]
    fn the_end_of_a_long_folder_stays_in_sight() {
        let mut fresh = Fresh::new(
            vec!["claude".into()],
            Some(format!("/{}/end", "x".repeat(300)).into()),
        );
        fresh.key(K::Enter);
        for lang in [Lang::En, Lang::Tr] {
            let line = fresh.line(lang, 60);
            assert!(
                line.contains("xx/end▏") && line.chars().count() <= 60,
                "{line}"
            );
        }
    }

    #[test]
    fn a_folder_in_the_home_is_written_short_and_opened_long() {
        let home = home().expect("HOME");
        assert_eq!(short(&format!("{home}/work")), "~/work");
        assert_eq!(short(&home), "~");
        assert_eq!(
            short(&format!("{home}2/work")),
            format!("{home}2/work"),
            "another person's"
        );
        assert_eq!(long("~/work"), format!("{home}/work"));
        assert_eq!(long("~other/work"), "~other/work");
    }
}
