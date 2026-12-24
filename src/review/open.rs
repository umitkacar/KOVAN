//! `kovan review --open`: a pull request out of a difference that a person has read.
//!
//! Only at a terminal, and nothing before a typed yes. KOVAN pushes nothing: the branch is on GitHub already. The difference
//! is GitHub's own, so what is read here is what others will see there, and not what this computer believes.
use super::{
    changed_file, clean, git,
    github::{self, encoded, Repo, DIFF, JSON},
    interactive, output, Leave, Review,
};
use crate::i18n::{fill, Lang, Msg};
use serde_json::{json, Value};
use std::{
    collections::BTreeSet,
    fmt::Write as _,
    fs::File,
    io::{self, IsTerminal, Read, Write as _},
};

const USAGE: &str = "use kovan review --open [BRANCH] [--base BRANCH] [--repo OWNER/REPO] [--title TEXT] [--body-file FILE] [--draft]";
/// GitHub's own limits.
const TITLE: usize = 256;
const TEXT: usize = 65_536;
/// So many commits and files are named; the others are counted.
const NAMED: usize = 20;
/// GitHub names no more files than this.
const FILES: usize = 300;

#[derive(Debug, Default, PartialEq)]
struct Wish<'a> {
    branch: Option<&'a str>,
    base: Option<&'a str>,
    repo: Option<&'a str>,
    title: Option<&'a str>,
    body: Option<&'a str>,
    draft: bool,
}

fn parse<'a>(args: &[&'a str]) -> Option<Wish<'a>> {
    let mut wish = Wish::default();
    let mut left = args.iter().copied();
    while let Some(arg) = left.next() {
        let place = match arg {
            "--draft" if !wish.draft => {
                wish.draft = true;
                continue;
            }
            "--base" => &mut wish.base,
            "--repo" => &mut wish.repo,
            "--title" => &mut wish.title,
            "--body-file" => &mut wish.body,
            name if !name.starts_with('-') && !name.is_empty() && wish.branch.is_none() => {
                wish.branch = Some(name);
                continue;
            }
            _ => return None,
        };
        if place.is_some() {
            return None;
        }
        *place = Some(left.next().filter(|value| !value.is_empty())?);
    }
    (wish.repo.is_none_or(super::is_repo)).then_some(wish)
}

/// What is sent is what is shown, sign for sign. So a tab becomes four spaces, the ends of the lines are of one kind, and a
/// text with signs that nobody can see goes back to its writer.
fn sendable(text: &str, what: &str) -> io::Result<String> {
    let text = text.replace("\r\n", "\n").replace('\t', "    ");
    let text = text.trim_end();
    for (n, line) in text.split('\n').enumerate() {
        if clean(line) != line {
            return Err(io::Error::other(format!(
                "{what}, line {}: a sign that cannot be shown; take it out",
                n + 1
            )));
        }
    }
    Ok(text.to_owned())
}

fn title(text: &str) -> io::Result<String> {
    let text = sendable(text.trim(), "the title")?;
    if text.is_empty() || text.contains('\n') || text.chars().count() > TITLE {
        return Err(io::Error::other(
            "a title is one line of 1 to 256 letters; give it with --title",
        ));
    }
    Ok(text)
}

fn text(text: &str) -> io::Result<String> {
    let text = sendable(text, "the text")?;
    if text.chars().count() > TEXT {
        return Err(io::Error::other(
            "the text is longer than GitHub takes: 65536 letters",
        ));
    }
    Ok(text)
}

fn file(path: &str) -> io::Result<String> {
    let mut bytes = Vec::new();
    let file = File::open(path)?;
    if !file.metadata()?.is_file() {
        return Err(io::Error::other("--body-file wants a plain file"));
    }
    file.take(4 * TEXT as u64 + 1).read_to_end(&mut bytes)?;
    String::from_utf8(bytes).map_err(|_| io::Error::other("--body-file: the text is not UTF-8"))
}

/// The files of the request whose lines stand nowhere in the difference: programs and pictures, and what GitHub leaves out.
fn unseen(view: &Review, files: &[Value]) -> Vec<String> {
    let mut shown = BTreeSet::new();
    for (i, &start) in view.files.iter().enumerate() {
        let end = view.files.get(i + 1).copied().unwrap_or(view.lines.len());
        let part = &view.lines[start..end];
        let binary = part
            .iter()
            .any(|l| l.starts_with("Binary files ") || l == "GIT binary patch");
        if let (false, Ok(file)) = (binary, changed_file(part)) {
            shown.insert(file.path);
        }
    }
    files
        .iter()
        .filter_map(|file| file["filename"].as_str())
        .map(clean)
        .filter(|name| !shown.contains(name))
        .collect()
}

struct Plan {
    host: String,
    repo: String,
    readers: Msg,
    base: String,
    branch: String,
    commit: String,
    commits: Vec<String>,
    count: u64,
    files: Vec<Value>,
    draft: bool,
    title: String,
    text: String,
}

fn list(out: &mut String, name: &str, lines: &[String], count: usize, lang: Lang) {
    for (n, line) in lines.iter().take(NAMED).enumerate() {
        let name = if n == 0 { name } else { "" };
        let _ = writeln!(out, "  {name:<12} {line}");
    }
    if count > NAMED.min(lines.len()) {
        let more = (count - NAMED.min(lines.len())).to_string();
        let _ = writeln!(
            out,
            "  {:<12} {}",
            "",
            fill(Msg::OpenMore.text(lang), &[&more])
        );
    }
}

impl Plan {
    /// Everything that the yes is for.
    fn shown(&self, seen: usize, view: &Review, lang: Lang) -> String {
        let word = |key: Msg| key.text(lang);
        let mut out = format!("\n{}\n\n", word(Msg::OpenNew));
        let sum = |key: &str| {
            self.files
                .iter()
                .filter_map(|f| f[key].as_u64())
                .sum::<u64>()
        };
        for (name, value) in [
            (
                Msg::OpenRepository,
                format!("{}/{}, {}", self.host, self.repo, word(self.readers)),
            ),
            (
                Msg::OpenInto,
                format!("{}  <-  {}", clean(&self.base), clean(&self.branch)),
            ),
            (Msg::OpenCommit, self.commit.clone()),
        ] {
            let _ = writeln!(out, "  {:<12} {value}", word(name));
        }
        let count = usize::try_from(self.count).unwrap_or(usize::MAX);
        list(&mut out, word(Msg::OpenCommits), &self.commits, count, lang);
        let files: Vec<String> = self
            .files
            .iter()
            .map(|f| {
                format!(
                    "{}  +{} -{}",
                    clean(f["filename"].as_str().unwrap_or("?")),
                    f["additions"],
                    f["deletions"]
                )
            })
            .collect();
        list(&mut out, word(Msg::OpenFiles), &files, files.len(), lang);
        let _ = writeln!(
            out,
            "  {:<12} +{} -{}",
            word(Msg::OpenTogether),
            sum("additions"),
            sum("deletions")
        );
        let draft = if self.draft {
            Msg::OpenIsDraft
        } else {
            Msg::OpenNoDraft
        };
        let _ = writeln!(out, "  {:<12} {}", word(Msg::OpenDraft), word(draft));
        let _ = writeln!(out, "  {:<12} {}", word(Msg::OpenTitle), self.title);
        let text = word(Msg::OpenText);
        if self.text.is_empty() {
            let _ = writeln!(out, "  {text:<12} {}", word(Msg::OpenNoText));
        }
        for (n, line) in self.text.lines().enumerate() {
            let _ = writeln!(out, "  {:<12} | {line}", if n == 0 { text } else { "" });
        }
        out.push('\n');
        if seen < view.lines.len() {
            let numbers = [seen.to_string(), view.lines.len().to_string()];
            let line = fill(word(Msg::OpenSeen), &numbers.each_ref().map(String::as_str));
            let _ = writeln!(out, "{line}");
        }
        let hidden = unseen(view, &self.files);
        if !hidden.is_empty() {
            let key = if hidden.len() == 1 {
                Msg::OpenUnseenOne
            } else {
                Msg::OpenUnseen
            };
            let mut names = hidden[..hidden.len().min(5)].join(", ");
            if hidden.len() > 5 {
                names.push_str(", ...");
            }
            let line = fill(word(key), &[&hidden.len().to_string(), &names]);
            let _ = writeln!(out, "{line}");
        }
        if self.files.len() >= FILES {
            let line = fill(word(Msg::OpenLimit), &[&FILES.to_string()]);
            let _ = writeln!(out, "{line}");
        }
        out
    }
}

/// The branch and the commit of this folder.
fn here() -> io::Result<(String, String)> {
    let ask = |args: &[&str], failure| match output(git()?.args(args), None, failure)? {
        (true, bytes) => Ok(String::from_utf8_lossy(&bytes).trim_end().to_owned()),
        _ => Err(io::Error::other(failure)),
    };
    Ok((
        ask(
            &["symbolic-ref", "--short", "-q", "HEAD"],
            "no branch here; name the one that is on GitHub",
        )?,
        ask(&["rev-parse", "--verify", "HEAD"], "no commit here yet")?,
    ))
}

/// Where the branch stands on GitHub, or None when it is not there.
fn there(repo: &Repo, branch: &str) -> io::Result<Option<String>> {
    let answer = repo.get(&format!("branches/{}", encoded(branch)), JSON)?;
    if answer.code == 404 {
        return Ok(None);
    }
    let commit = answer.good("the branch")?.json()?["commit"]["sha"]
        .as_str()
        .filter(|sha| sha.len() >= 40 && sha.bytes().all(|b| b.is_ascii_hexdigit()))
        .map(str::to_owned);
    commit
        .map(Some)
        .ok_or_else(|| io::Error::other("unexpected answer of GitHub about the branch"))
}

fn plan(wish: &Wish<'_>) -> io::Result<(Plan, Repo)> {
    let about = github::describe(wish.repo)?;
    let word = |value: &Value| value.as_str().unwrap_or_default().to_owned();
    let name = word(&about["nameWithOwner"]);
    let host = word(&about["url"])
        .strip_prefix("https://")
        .and_then(|url| url.split('/').next())
        .unwrap_or_default()
        .to_owned();
    if !super::is_repo(&name) || host.is_empty() {
        return Err(io::Error::other(
            "unexpected answer of gh about the repository",
        ));
    }
    if about["isFork"] != json!(false) {
        return Err(io::Error::other(format!(
            "{name} is a fork. KOVAN opens requests inside one repository only; use gh pr create"
        )));
    }
    let repo = Repo::at(&host, &name);
    let own = match wish.branch {
        Some(_) => None,
        None if wish.repo.is_some() => {
            return Err(io::Error::other("with --repo name the branch, too"))
        }
        None => Some(here()?),
    };
    let branch = match (&own, wish.branch) {
        (Some((branch, _)), _) => branch.clone(),
        (_, named) => named.unwrap_or_default().to_owned(),
    };
    let plain = branch
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || b"/._-".contains(&b));
    let line = if plain {
        format!(": git push -u origin {branch}")
    } else {
        String::new()
    };
    let Some(commit) = there(&repo, &branch)? else {
        return Err(io::Error::other(format!(
            "{} is not on {host}/{name} yet. KOVAN pushes nothing{line}",
            clean(&branch)
        )));
    };
    if let Some((_, mine)) = own.filter(|(_, mine)| *mine != commit) {
        return Err(io::Error::other(format!(
            "GitHub has {} at {}, this folder is at {}. KOVAN pushes nothing{line}",
            clean(&branch),
            &commit[..12],
            mine.get(..12).unwrap_or(&mine)
        )));
    }
    let base = match wish.base {
        Some(base) => base.to_owned(),
        None => word(&about["defaultBranchRef"]["name"]),
    };
    let range = format!("compare/{}...{commit}", encoded(&base));
    let what = format!("{} against {}", clean(&branch), clean(&base));
    let compared = repo.get(&range, JSON)?.good(&what)?.json()?;
    let count = compared["ahead_by"].as_u64().unwrap_or_default();
    if count == 0 {
        return Err(io::Error::other(format!(
            "{} has nothing that {} does not have",
            clean(&branch),
            clean(&base)
        )));
    }
    let owner = name.split('/').next().unwrap_or_default();
    let open = format!(
        "pulls?state=open&per_page=100&head={}:{}",
        encoded(owner),
        encoded(&branch).replace('/', "%2F")
    );
    let open = repo.get(&open, JSON)?.good("the open requests")?.json()?;
    let same =
        |one: &&Value| one["head"]["ref"] == json!(branch) && one["base"]["ref"] == json!(base);
    if let Some(one) = open.as_array().into_iter().flatten().find(same) {
        return Err(io::Error::other(format!(
            "request {} is open for this branch already: {}",
            one["number"],
            clean(one["html_url"].as_str().unwrap_or_default())
        )));
    }
    let messages: Vec<&str> = compared["commits"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|c| c["commit"]["message"].as_str())
        .collect();
    let only = (count == 1).then(|| messages.first().copied()).flatten();
    let (first, rest) = only
        .map(|m| m.split_once('\n').unwrap_or((m, "")))
        .unwrap_or_default();
    let plan = Plan {
        readers: match about["visibility"].as_str() {
            Some("PRIVATE") => Msg::OpenPrivate,
            Some("INTERNAL") => Msg::OpenInternal,
            _ => Msg::OpenPublic,
        },
        title: match wish.title {
            Some(text) => title(text)?,
            None if only.is_none() => {
                return Err(io::Error::other(
                    "there are several commits; give the request a name with --title",
                ))
            }
            None => title(first)?,
        },
        text: match wish.body {
            Some(path) => text(&file(path)?)?,
            None => text(rest.trim_start_matches('\n'))?,
        },
        commits: messages
            .iter()
            .map(|m| clean(m.lines().next().unwrap_or_default()))
            .collect(),
        count,
        files: compared["files"].as_array().cloned().unwrap_or_default(),
        draft: wish.draft,
        host,
        repo: name,
        base,
        branch,
        commit,
    };
    Ok((plan, repo))
}

fn yes(lang: Lang) -> io::Result<bool> {
    use rustix::termios::{tcflush, QueueSelector};
    let words: &[&str] = match lang {
        Lang::Tr => &["evet", "yes"],
        Lang::En => &["yes"],
    };
    let named = words.join(Msg::OpenOr.text(lang));
    print!("{}", fill(Msg::OpenQuestion.text(lang), &[&named]));
    io::stdout().flush()?;
    // Whatever was typed before the question stood there is no answer to it.
    tcflush(io::stdin(), QueueSelector::IFlush)?;
    let mut line = String::new();
    io::stdin().read_line(&mut line)?;
    Ok(words.contains(&line.trim_end_matches(['\n', '\r'])))
}

pub(super) fn run(args: &[&str]) -> io::Result<()> {
    let wish = parse(args).ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, USAGE))?;
    if !io::stdin().is_terminal() || !io::stdout().is_terminal() {
        return Err(io::Error::other(
            "a pull request is opened by a person at a terminal",
        ));
    }
    let lang = Lang::from_env();
    let nothing = || io::Error::other(Msg::OpenNothing.text(lang));
    let (plan, repo) = plan(&wish)?;
    let range = format!("compare/{}...{}", encoded(&plan.base), plan.commit);
    let diff = repo.get(&range, DIFF)?.good("the difference")?;
    let heading = format!(
        "{}   {}   {} <- {}",
        Msg::OpenNotYet.text(lang),
        plan.repo,
        clean(&plan.base),
        clean(&plan.branch)
    );
    let view = Review::patch(heading, &diff.body)?;
    let Some(seen) = interactive(&view, Leave::GoOn, lang)? else {
        return Err(nothing());
    };
    print!("{}", plan.shown(seen, &view, lang));
    if !yes(lang)? {
        return Err(nothing());
    }
    // The yes was for this commit.
    if there(&repo, &plan.branch)?.as_ref() != Some(&plan.commit) {
        return Err(io::Error::other(
            "the branch has moved on GitHub since you read it; nothing was opened",
        ));
    }
    let body = json!({"title": plan.title, "body": plan.text, "head": plan.branch, "base": plan.base, "draft": plan.draft});
    let answer = repo.send("pulls", &body).map_err(|error| {
        io::Error::other(format!(
            "{error}. The request may be open all the same: look before you try again, https://{}/{}/pulls",
            plan.host, plan.repo
        ))
    })?;
    let opened = answer.good("the pull request")?.json()?;
    let (number, url) = (
        &opened["number"],
        clean(opened["html_url"].as_str().unwrap_or_default()),
    );
    let number = number.to_string();
    println!("{}", fill(Msg::OpenDone.text(lang), &[&number, &url]));
    if opened["head"]["sha"] != json!(plan.commit) {
        return Err(io::Error::other(format!(
            "somebody pushed in that moment. The request holds a commit that nobody has read here: {}",
            clean(opened["head"]["sha"].as_str().unwrap_or("unknown"))
        )));
    }
    println!("{}", fill(Msg::OpenComments.text(lang), &[&number]));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::untranslated;

    #[test]
    fn everything_above_the_question_has_both_languages() {
        let plan = |readers, draft, text: &str, files: usize| Plan {
            host: "github.com".into(),
            repo: "ada/garden".into(),
            readers,
            base: "main".into(),
            branch: "work".into(),
            commit: "a1b2".into(),
            commits: vec!["Water".into()],
            count: 40,
            files: (0..files)
                .map(|n| json!({"filename": format!("f{n}"), "additions": 2, "deletions": 1}))
                .collect(),
            draft,
            title: "Water".into(),
            text: text.into(),
        };
        let view = Review::patch(String::new(), b"+one\n+two\n").unwrap();
        let names = [
            "github", "com", "ada", "garden", "main", "work", "Water", "pull", "request",
        ];
        for plan in [
            plan(Msg::OpenPublic, true, "", 1),
            plan(Msg::OpenPrivate, false, "Water", 2),
            plan(Msg::OpenInternal, false, "", FILES),
        ] {
            let en = plan.shown(1, &view, Lang::En);
            let tr = plan.shown(1, &view, Lang::Tr);
            let mut left = untranslated(&en, &tr, &names);
            // Two names that are the same in both.
            left.retain(|word| word != "Commit" && word != "GitHub");
            assert_eq!(left, [""; 0], "{en}\n{tr}");
            assert_eq!(en.lines().count(), tr.lines().count());
        }
    }
}
