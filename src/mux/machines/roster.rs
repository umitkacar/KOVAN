//! Optional read-only adapter. A roster label can never authorize a terminal.
use super::{clean, exchange};
use crate::rail::Item;
use serde::{Deserialize, Serialize};
use std::{
    io,
    process::Command,
    sync::{Arc, Mutex},
    thread,
    time::Duration,
};

#[derive(Serialize, Deserialize)]
pub(super) struct Seat {
    codename: String,
    role: String,
    terminal_backend: String,
    agent_ready: bool,
    alive: bool,
}
impl Seat {
    fn state(&self) -> &'static str {
        if !self.alive {
            "offline"
        } else if self.agent_ready {
            "ready"
        } else {
            "present"
        }
    }
}

fn read() -> io::Result<Vec<Seat>> {
    let mut command = Command::new("mesh-list");
    command
        .arg("--json")
        .env_remove("TMUX")
        .env_remove("TMUX_PANE");
    let bytes = exchange(command, None)?;
    let mut rows = Vec::new();
    for entry in serde_json::Deserializer::from_slice(&bytes).into_iter::<Seat>() {
        let mut seat = entry?;
        seat.codename = clean(&seat.codename);
        seat.role = clean(&seat.role);
        seat.terminal_backend = clean(&seat.terminal_backend);
        if seat.codename.is_empty() {
            return Err(io::Error::other("missing roster name"));
        }
        rows.push(seat);
    }
    Ok(rows)
}
pub(super) fn list_with_local(mux: &super::Mux, json: bool) -> io::Result<()> {
    let seats = read()?;
    let mut rows: Vec<_> = seats
        .iter()
        .map(|s| {
            let mut value = serde_json::json!(s);
            value["registered"] = true.into();
            value
        })
        .collect();
    let mut seen: std::collections::HashSet<String> =
        seats.iter().map(|s| s.codename.clone()).collect();
    for row in super::inventory(mux)?.panes {
        if !row.available || row.state == "shell" {
            continue;
        }
        let Some((prefix, name)) = row.window.split_once('-') else {
            continue;
        };
        if !prefix
            .strip_prefix('T')
            .is_some_and(|n| n.parse::<u32>().is_ok())
            || super::session_name(name).is_err()
            || !seen.insert(name.into())
        {
            continue;
        }
        rows.push(serde_json::json!({"codename":name,"role":"local-only","registered":false,"agent_ready":false,
           "terminal_backend":"tmux","alive":false,"pane_present":true,"session":row.session}));
    }
    if json {
        println!("{}", serde_json::to_string(&rows)?)
    } else {
        for s in &seats {
            println!(
                "{} · {} · {} · {}",
                s.codename,
                s.role,
                s.terminal_backend,
                s.state()
            )
        }
        for row in &rows[seats.len()..] {
            println!(
                "{} · local only · unregistered",
                row["codename"].as_str().unwrap_or_default()
            )
        }
    }
    Ok(())
}
pub(super) fn list(json: bool) -> io::Result<()> {
    let seats = read()?;
    if json {
        println!("{}", serde_json::to_string(&seats)?);
    } else {
        for s in seats {
            println!(
                "{} · {} · {} · {}",
                s.codename,
                s.role,
                s.terminal_backend,
                s.state()
            );
        }
    }
    Ok(())
}

pub(super) struct Monitor(Arc<Mutex<Option<Vec<Seat>>>>);
impl Monitor {
    pub(super) fn new() -> Self {
        let value = Self(Arc::default());
        let weak = Arc::downgrade(&value.0);
        thread::spawn(move || {
            while weak.strong_count() > 0 {
                let result = read().ok();
                if let Some(s) = weak.upgrade() {
                    *s.lock().unwrap() = result;
                }
                thread::sleep(Duration::from_secs(5));
            }
        });
        value
    }
    pub(super) fn append(&self, items: &mut Vec<Item>) {
        let data = self.0.lock().unwrap();
        let mut push = |label: &str, state: &str| {
            items.push(Item {
                jobs: None,
                key: format!("@roster/{}", items.len()),
                label: label.into(),
                group: "Roster · read only".into(),
                active: false,
                state: state.into(),
                permission: false,
            });
        };
        match data.as_deref() {
            None => push("Roster", "offline"),
            Some([]) => push("Roster", "empty"),
            Some(seats) => {
                for s in seats {
                    push(&s.codename, s.state());
                }
            }
        }
    }
}
