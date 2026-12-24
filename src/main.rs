mod account;
mod board;
mod detect;
mod doctor;
mod extras;
mod i18n;
mod mux;
mod observe;
mod of_a_session;
mod rail;
mod review;
mod sample;
mod sidebar;
mod tools;
mod watch;
mod zoom;
fn main() {
    of_a_session::leave_behind();
    if let Err(error) = mux::run() {
        eprintln!("kovan: {error}");
        std::process::exit(1);
    }
}

/// Use the executable built from this checkout. Deliberately never look up
/// a different client on PATH: old distro versions have a different protocol.
fn core_path() -> &'static std::path::Path {
    static CORE: std::sync::OnceLock<std::path::PathBuf> = std::sync::OnceLock::new();
    CORE.get_or_init(|| {
        let path = std::env::current_exe().expect("cannot resolve KOVAN executable");
        let dir = path.parent().expect("KOVAN path has no directory");
        if dir.file_name().is_some_and(|name| name == "bin") {
            return dir.parent().unwrap_or(dir).join("lib/kovan/tmux");
        }
        let direct = dir.join("core/tmux");
        if direct.is_file() {
            return direct;
        }
        dir.parent().unwrap_or(dir).join("core/tmux")
    })
    .as_path()
}
