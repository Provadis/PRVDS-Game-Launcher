//! Starting a game.

use std::path::Path;

use crate::bookmarks::open_program;
use crate::error::{Error, IoContext, Result};
use crate::model::Game;
use crate::msg;

/// Whether there is something to start. Checked before any bookmark opens.
pub fn check_startable(game: &Game) -> Result<()> {
    if !game.shortcut_path.is_empty() {
        if !Path::new(&game.shortcut_path).exists() {
            return Err(Error::Reason(msg!(
                "Verknüpfung nicht gefunden: {path}",
                path = game.shortcut_path
            )));
        }
        return Ok(());
    }
    let target = game.launch_target.as_deref().ok_or_else(|| {
        Error::Reason(msg!(
            "Für dieses Spiel ist nicht bekannt, wie es gestartet wird"
        ))
    })?;
    if !target.contains("://") && !Path::new(target).exists() {
        return Err(Error::Reason(msg!(
            "Programm nicht gefunden: {path}",
            path = target
        )));
    }
    Ok(())
}

/// Starts a game: through its shortcut (desktop imports) or straight via the
/// store URL / exe the launcher told us (connector games).
pub fn start(game: &Game) -> Result<()> {
    check_startable(game)?;
    if !game.shortcut_path.is_empty() {
        return open::that_detached(&game.shortcut_path).ctx(&game.shortcut_path);
    }
    let target = game.launch_target.as_deref().unwrap_or_default();
    if target.contains("://") {
        return open::that_detached(target).ctx(target);
    }
    let mut cmd = std::process::Command::new(target);
    cmd.args(split_args(game.launch_args.as_deref().unwrap_or("")));
    if let Some(dir) = Path::new(target).parent() {
        cmd.current_dir(dir);
    }
    match cmd.spawn() {
        // ERROR_ELEVATION_REQUIRED: only the shell can ask for admin rights.
        Err(e) if e.raw_os_error() == Some(740) => {
            open_program(Path::new(target), game.launch_args.as_deref())
        }
        other => other.map(|_| ()).ctx(target),
    }
}

/// Splits a command line into arguments, keeping "quoted parts" together.
fn split_args(args: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut quoted = false;
    for c in args.chars() {
        match c {
            '"' => quoted = !quoted,
            c if c.is_whitespace() && !quoted => {
                if !cur.is_empty() {
                    out.push(std::mem::take(&mut cur));
                }
            }
            c => cur.push(c),
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::Library;
    use crate::model::NewGame;

    #[test]
    fn splits_arguments() {
        assert_eq!(
            split_args(r#" -w "C:\My Games\a.ini"  --name="x y" "#),
            ["-w", r"C:\My Games\a.ini", "--name=x y"]
        );
        assert!(split_args("  ").is_empty());
    }

    #[test]
    fn says_why_a_game_cannot_start() {
        let lib = Library::open_in_memory().unwrap();
        let tmp = tempfile::tempdir().unwrap();
        let there = tmp.path().join("game.exe");
        std::fs::write(&there, "x").unwrap();
        let there = there.to_string_lossy().into_owned();
        let check = |shortcut: &str, target: Option<&str>| {
            let game = lib.add_game(&NewGame {
                name: "Hades II".into(),
                shortcut_path: shortcut.into(),
                launch_target: target.map(Into::into),
                ..Default::default()
            });
            check_startable(&game.unwrap()).is_ok()
        };
        assert!(check(&there, None));
        assert!(check("", Some(&there)));
        assert!(check("", Some("steam://rungameid/1")));
        assert!(!check("C:/weg.lnk", Some(&there)));
        assert!(!check("", Some("C:/weg.exe")));
        assert!(!check("", None));
    }
}
