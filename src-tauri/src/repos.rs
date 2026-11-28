//! The repos and project actions the picker offers, carried over from the
//! launcher. Both are only read.

use std::io;
use std::path::{Path, PathBuf};

use serde::Serialize;
use serde_json::Value;

use crate::state;

/// A folder the picker lists.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Repo {
    pub name: String,
    pub path: PathBuf,
    /// The root folder itself, which need not be a repo.
    pub root: bool,
}

/// The git repos directly under `root`, by name, and then `root` itself. A
/// root that cannot be read gives nothing.
pub fn repos_under(root: &Path) -> Vec<Repo> {
    let Ok(entries) = std::fs::read_dir(root) else { return Vec::new() };
    let mut repos: Vec<Repo> = entries
        .flatten()
        .map(|entry| entry.path())
        // A worktree or submodule has a `.git` file instead of a folder.
        .filter(|path| path.join(".git").exists())
        .map(|path| Repo { name: folder_name(&path), path, root: false })
        .collect();
    repos.sort_by_key(|repo| repo.name.to_lowercase());
    repos.push(Repo { name: folder_name(root), path: root.to_owned(), root: true });
    repos
}

fn folder_name(path: &Path) -> String {
    path.file_name().map_or_else(
        || path.display().to_string(),
        |name| name.to_string_lossy().into_owned(),
    )
}

/// A command the user saved for a repo.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Action {
    pub name: String,
    /// The command line, as `cmd` takes it.
    pub run: String,
}

/// The actions of the repo in `folder`, from the launcher's actions file:
/// `{ "<folder name>": [{ "name": ..., "run": ... }] }`. Entries without both
/// are passed over. A missing file has no actions.
pub fn actions_in(file: &Path, folder: &Path) -> io::Result<Vec<Action>> {
    let bytes = match std::fs::read(file) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(error),
    };
    // Some editors put a byte-order mark first.
    let all: serde_json::Map<String, Value> =
        serde_json::from_slice(bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&bytes))?;
    let name = folder_name(folder).to_lowercase();
    let text = |action: &Value, key: &str| {
        action.get(key).and_then(Value::as_str).filter(|text| !text.is_empty()).map(str::to_owned)
    };
    Ok(all
        .iter()
        .find(|(repo, _)| repo.to_lowercase() == name)
        .and_then(|(_, actions)| actions.as_array())
        .into_iter()
        .flatten()
        .filter_map(|action| Some(Action { name: text(action, "name")?, run: text(action, "run")? }))
        .collect())
}

// ---------------------------------------------------------------- app commands

// Both read the disk, so they run off the main thread.

#[tauri::command(async)]
pub fn list_repos() -> Vec<Repo> {
    repos_under(&state::saved_settings().root)
}

#[tauri::command(async)]
pub fn project_actions(folder: PathBuf) -> Result<Vec<Action>, String> {
    let file = state::saved_settings().actions_file;
    actions_in(&file, &folder).map_err(|error| format!("{}: {error}", file.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    struct TempDir(PathBuf);

    impl TempDir {
        fn new(name: &str) -> TempDir {
            let path = std::env::temp_dir()
                .join(format!("agent-deck-repos-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&path);
            std::fs::create_dir_all(&path).unwrap();
            TempDir(path)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn lists_the_repos_under_the_root_and_the_root_itself() {
        let root = TempDir::new("list");
        for repo in ["js-fps", "Cozy-game"] {
            std::fs::create_dir_all(root.0.join(repo).join(".git")).unwrap();
        }
        // A worktree, a plain folder and a file.
        std::fs::create_dir_all(root.0.join("worktree")).unwrap();
        std::fs::write(root.0.join("worktree").join(".git"), "gitdir: x").unwrap();
        std::fs::create_dir_all(root.0.join("notes")).unwrap();
        std::fs::write(root.0.join("ai-launcher.ps1"), "").unwrap();

        let repos = repos_under(&root.0);
        let names: Vec<&str> = repos.iter().map(|repo| repo.name.as_str()).collect();
        assert_eq!(&names[..3], ["Cozy-game", "js-fps", "worktree"]);
        assert_eq!(repos.len(), 4);
        assert_eq!(repos[3].path, root.0);
        assert!(repos[3].root);
        assert!(repos[..3].iter().all(|repo| !repo.root));

        assert_eq!(repos_under(&root.0.join("missing")), []);
    }

    #[test]
    fn actions_are_found_by_the_repos_folder_name() {
        let dir = TempDir::new("actions");
        let file = dir.0.join("actions.json");
        std::fs::write(
            &file,
            "\u{feff}{\"js-fps\": [\
             {\"name\": \"Dev server\", \"run\": \"call npm run dev\"},\
             {\"name\": \"No command\"},\
             {\"run\": \"echo unnamed\"}]}",
        )
        .unwrap();

        let dev = Action { name: "Dev server".into(), run: "call npm run dev".into() };
        let folder = Path::new(r"C:\repos\JS-FPS\");
        assert_eq!(actions_in(&file, folder).unwrap(), [dev]);
        assert_eq!(actions_in(&file, Path::new(r"C:\repos\other")).unwrap(), []);
        assert_eq!(actions_in(&dir.0.join("missing.json"), folder).unwrap(), []);

        std::fs::write(&file, "{ not json").unwrap();
        assert!(actions_in(&file, folder).is_err());
    }
}
