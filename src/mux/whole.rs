//! Whether tmux has filled in an answer to its end.
//!
//! tmux gives a format 100 ms. After that every part of it that has to be worked out, as `#{?name,1,0}` or `#{s/a/b/:name}`,
//! becomes empty, and the client still ends with success and without a word (format.c, FORMAT_TIME_LIMIT). On a computer under
//! a heavy load the server can stand still for longer than that, and then a live agent looks like one that has gone. So a
//! mark of the same kind stands behind the format: when the time was over anywhere before it, it is empty as well.

use std::{io, time::Duration};

pub(super) const SHOWN: &str = "~whole~";
pub(super) const MARK: &str = "#{?pid,~whole~,}";
/// How often a question is asked before it counts as not answered. Under a load one answer in ten can be cut, so a few in a
/// row are no rare thing for a view that looks many times in a second.
pub(super) const TRIES: usize = 8;
pub(super) const PAUSE: Duration = Duration::from_millis(20);

/// Commands that only read. Any other one must never run twice.
const READS: [&str; 6] = [
    "list-panes",
    "list-windows",
    "list-sessions",
    "list-clients",
    "display-message",
    "show-options",
];

/// The same kind as a question that ran into its time: whoever can ask later, or keeps what it knew, does so.
pub(super) fn unanswered() -> io::Error {
    io::Error::new(
        io::ErrorKind::TimedOut,
        "tmux did not answer to its end; this computer is very busy",
    )
}

/// A question with the mark.
#[derive(Debug, PartialEq)]
pub(super) struct Marked {
    /// Where the format stands among the arguments.
    pub(super) at: usize,
    pub(super) format: String,
    /// `display-message` has one answer, always. A list has a row for each member, and none for nobody.
    one: bool,
}

/// None: nothing in it can be cut, or something here does more than read.
pub(super) fn marked(args: &[&str]) -> Option<Marked> {
    let reads = |part: &[&str]| {
        let name = part.iter().find(|word| !word.starts_with('-'));
        // Without -p it is shown to a person.
        name.is_some_and(|name| {
            READS.contains(name) && (*name != "display-message" || prints(part))
        })
    };
    if !args.split(|word| *word == ";").all(reads) {
        return None;
    }
    let last = args.rsplit(|word| *word == ";").next()?;
    let one = last.contains(&"display-message");
    let at = if one {
        args.len() - 1
    } else {
        args.len() - last.len() + last.iter().position(|word| *word == "-F")? + 1
    };
    let format = args.get(at)?;
    worked_out(format).then(|| Marked {
        at,
        format: format!("{format}{MARK}"),
        one,
    })
}

fn prints(part: &[&str]) -> bool {
    part.iter()
        .any(|word| matches!(*word, "-p" | "-pt" | "-pF"))
}

/// Whether anything in it is more than a plain name. Plain names are never left out.
fn worked_out(format: &str) -> bool {
    format.split("#{").skip(1).any(|part| {
        let name = part.split('}').next().unwrap_or_default();
        !name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_-@".contains(&b))
    })
}

impl Marked {
    /// `reply` as tmux wrote it, with its line ends: a row that was cut to nothing is a line end alone.
    pub(super) fn is_whole(&self, reply: &str) -> bool {
        if self.one {
            line_is_whole(reply.trim_end_matches('\n'))
        } else {
            reply.lines().all(line_is_whole)
        }
    }
}

pub(super) fn line_is_whole(line: &str) -> bool {
    line.ends_with(SHOWN)
}

pub(super) fn unmarked(reply: &str) -> String {
    let lines: Vec<_> = reply
        .split('\n')
        .map(|line| line.strip_suffix(SHOWN).unwrap_or(line))
        .collect();
    lines.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn place(args: &[&str]) -> Option<usize> {
        marked(args).map(|question| question.at)
    }

    #[test]
    fn a_reading_gets_the_mark_and_nothing_else_does() {
        let question = marked(&["-N", "list-panes", "-a", "-F", "#{?x,1,0}"]).unwrap();
        assert_eq!(question.at, 4);
        assert_eq!(question.format, format!("#{{?x,1,0}}{MARK}"));
        let long = "-N show-options -Awv synchronize-panes ; display-message -p #{?x,1,0}";
        for (words, at) in [
            ("display-message -p -t %1 #{s/a/b/:pane_title}", Some(4)),
            ("display-message -pt %1 #{==:#{pane_id},%1}", Some(3)),
            // The format is found behind the filter, and before the target.
            (
                "list-panes -f #{==:#{pane_id},%1} -F #{?x,1,0} -t $1",
                Some(4),
            ),
            (long, Some(7)),
            // Plain names are never left out.
            ("list-sessions -F #{session_id}:#{@kovan-name}", None),
            // These would make a second window, or type twice.
            ("new-window -P -F #{?x,1,0}", None),
            ("split-window -P -F #{?x,1,0}", None),
            ("send-keys a ; display-message -p #{?x,1,0}", None),
            ("display-message -p #{?x,1,0} ; kill-pane", None),
            // Seen by a person, not read by us.
            ("display-message #{?x,1,0}", None),
            ("display-message hello ; list-panes -F #{?x,1,0}", None),
        ] {
            let args: Vec<_> = words.split(' ').collect();
            assert_eq!(place(&args), at, "{words}");
        }
    }

    #[test]
    fn a_cut_answer_is_known_wherever_it_stands() {
        let list = marked(&["list-panes", "-F", "#{?x,1,0}"]).unwrap();
        for (reply, whole) in [
            ("a~whole~\nb~whole~\n", true),
            ("a\nb~whole~\n", false),
            ("a~whole~\nb\n", false),
            // Nobody is there, and one who was cut to nothing.
            ("", true),
            ("\n", false),
            ("a~whole~\n\n", false),
        ] {
            assert_eq!(list.is_whole(reply), whole, "{reply:?}");
        }
        let one = marked(&["display-message", "-p", "#{?x,1,0}"]).unwrap();
        for (reply, whole) in [
            ("off\na~whole~\n", true),
            ("off\na\n", false),
            ("\n", false),
            ("", false),
        ] {
            assert_eq!(one.is_whole(reply), whole, "{reply:?}");
        }
        assert_eq!(unmarked("a~whole~\nb\n~whole~"), "a\nb\n");
    }
}
