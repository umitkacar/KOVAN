//! The screens of many panes in one request. Each tmux client costs some milliseconds, and a reading of a server with thirty
//! agents would start thirty of them.
use super::Mux;
use std::{
    collections::hash_map::RandomState,
    hash::BuildHasher,
    io::{Read, Write},
    process::Stdio,
    thread,
    time::Duration,
};
use wait_timeout::ChildExt;

/// Where a screen is, and whether its attributes are wanted.
pub(super) struct Wanted {
    pub target: String,
    pub styled: bool,
}

/// The words for tmux. A line of its own stands before each screen, and one behind the last. It is new in each request, so
/// no screen can hold it.
fn request(wanted: &[Wanted], mark: &str) -> String {
    let mut words = String::new();
    for (n, one) in wanted.iter().enumerate() {
        let styled = if one.styled { " -e" } else { "" };
        words += &format!("display-message -p '{mark}-{n}'\n");
        words += &format!("capture-pane -p{styled} -t '{}'\n", one.target);
    }
    words + &format!("display-message -p '{mark}-{}'\n", wanted.len())
}

/// The screens between the marks. None in the place of a pane that has gone meanwhile: there tmux writes nothing, and a
/// screen has at least a line end. None for all when a mark is missing.
fn between(answer: &str, count: usize, mark: &str) -> Option<Vec<Option<String>>> {
    let mut rest = answer.strip_prefix(&format!("{mark}-0\n"))?;
    let mut found = Vec::with_capacity(count);
    for n in 1..=count {
        let line = format!("{mark}-{n}\n");
        let at = if rest.starts_with(&line) {
            0
        } else {
            rest.find(&format!("\n{line}"))? + 1
        };
        let (screen, behind) = rest.split_at(at);
        found.push((!screen.is_empty()).then(|| screen.trim_end_matches('\n').to_owned()));
        rest = &behind[line.len()..];
    }
    rest.is_empty().then_some(found)
}

impl Mux {
    /// None: ask for each one by itself. When tmux does not answer in time all of them are unavailable, because it would
    /// not answer the next question either.
    pub(super) fn screens(
        &self,
        wanted: &[Wanted],
        timeout: Duration,
    ) -> Option<Vec<Option<String>>> {
        let plain = |c: char| c.is_ascii_digit() || "$@%:.".contains(c);
        if wanted.len() < 2 || !wanted.iter().all(|one| one.target.chars().all(plain)) {
            return None;
        }
        let mark = format!("kovan-{:016x}", RandomState::new().hash_one(wanted.len()));
        let words = request(wanted, &mark);
        let program = ["-N", "source-file", "-"];
        let none = || Some(wanted.iter().map(|_| None).collect());
        // It ends with an error when one of the panes has gone. The marks say what has come.
        let read = |answer: &[u8]| between(&String::from_utf8_lossy(answer), wanted.len(), &mark);
        match super::wire::ask(&self.socket, &program, Some(words.as_bytes()), timeout) {
            Ok(Some(reply)) => return read(&reply.out),
            Err(_) => return none(),
            Ok(None) => {}
        }
        let mut child = self
            .client(&program)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .ok()?;
        let mut asks = child.stdin.take()?;
        thread::spawn(move || asks.write_all(words.as_bytes()));
        let mut says = child.stdout.take()?;
        let reader = thread::spawn(move || {
            let mut bytes = Vec::new();
            says.read_to_end(&mut bytes).map(|_| bytes)
        });
        if !matches!(child.wait_timeout(timeout), Ok(Some(_))) {
            let _ = child.kill();
            let _ = child.wait();
            return none();
        }
        read(&reader.join().ok()?.ok()?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_screen_stands_between_two_marks() {
        let wanted = [("$1:@2.%3", true), ("$1:@2.%4", false)].map(|(target, styled)| Wanted {
            target: target.into(),
            styled,
        });
        assert_eq!(
            request(&wanted, "m"),
            "display-message -p 'm-0'\ncapture-pane -p -e -t '$1:@2.%3'\n\
             display-message -p 'm-1'\ncapture-pane -p -t '$1:@2.%4'\ndisplay-message -p 'm-2'\n"
        );
        let screens = |answer: &str| between(answer, 3, "m");
        // As a request of its own gives it: without the empty lines at the end. A pane that has gone has said nothing.
        assert_eq!(
            screens("m-0\none\ntwo\n\n\nm-1\nm-2\n\n\nm-3\n"),
            Some(vec![Some("one\ntwo".into()), None, Some(String::new())])
        );
        // Text that looks like a mark, but not at the beginning of a line or with something behind it.
        assert_eq!(
            screens("m-0\nx m-1\nm-1 y\nm-1\na\nm-2\nb\nm-3\n"),
            Some(vec![
                Some("x m-1\nm-1 y".into()),
                Some("a".into()),
                Some("b".into())
            ])
        );
        for cut in [
            "",
            "m-0\n",
            "m-0\na\nm-1\nb\nm-2\nc\n",
            "m-0\na\nm-1\nb\nm-2\nc\nm-3\nmore\n",
            "x\nm-0\nm-1\nm-2\nm-3\n",
        ] {
            assert_eq!(screens(cut), None, "{cut:?}");
        }
    }
}
