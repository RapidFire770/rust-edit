// What the project browser changes on disk: new folders, copies, moves, and
// deletes. `destination` refuses a name that is already taken.

use std::fs::{self, OpenOptions};
use std::io;
use std::path::{Path, PathBuf};

/// Turn what the user typed into a full path. Relative paths start at the
/// project folder and `~` is the home folder. A folder that exists, or a trailing slash, means "put it in
/// there under the name it has now".
pub fn destination(root: &Path, typed: &str, source: Option<&Path>) -> Result<PathBuf, String> {
    if typed.trim().is_empty() {
        return Err("Type a path first".to_string());
    }
    let mut path = root.join(crate::fs_access::expand_home(typed));
    if let Some(source) = source {
        if typed.ends_with('/') || path.is_dir() {
            path.push(source.file_name().unwrap_or_default());
        }
    }
    if fs::symlink_metadata(&path).is_ok() {
        return Err("That name is already taken".to_string());
    }
    match path.parent() {
        Some(parent) if parent.is_dir() => Ok(path),
        _ => Err("The folder to put it in does not exist".to_string()),
    }
}

pub fn copy_file(from: &Path, to: &Path) -> io::Result<()> {
    let mut source = fs::File::open(from)?;
    // `fs::copy` would overwrite a file created since `destination` looked.
    let mut target = OpenOptions::new().write(true).create_new(true).open(to)?;
    let copied = io::copy(&mut source, &mut target)
        .and_then(|_| target.set_permissions(source.metadata()?.permissions()));
    if copied.is_err() {
        let _ = fs::remove_file(to);
    }
    copied
}

pub fn move_item(from: &Path, to: &Path) -> Result<(), String> {
    if to.starts_with(from) {
        return Err("A folder cannot be moved into itself".to_string());
    }
    fs::rename(from, to).map_err(|err| match err.kind() {
        io::ErrorKind::CrossesDevices => "Cannot move it to another disk. Copy it instead".into(),
        _ => err.to_string(),
    })
}

/// Delete a file, or a folder with everything in it. A link is removed and
/// what it points at stays.
pub fn delete_item(path: &Path) -> io::Result<()> {
    if fs::symlink_metadata(path)?.is_dir() {
        fs::remove_dir_all(path)
    } else {
        fs::remove_file(path)
    }
}

/// `path` with every link in its parent folder resolved. The last name is kept
/// as it is, so a link stands for itself.
pub fn resolve_parent(path: &Path) -> Option<PathBuf> {
    let parent = path.parent().filter(|dir| !dir.as_os_str().is_empty());
    let parent = fs::canonicalize(parent.unwrap_or(Path::new("."))).ok()?;
    Some(parent.join(path.file_name()?))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::{symlink, PermissionsExt};

    fn project(name: &str) -> PathBuf {
        let root =
            std::env::temp_dir().join(format!("rust-edit-files-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("src")).unwrap();
        fs::write(root.join("src/main.rs"), "main").unwrap();
        fs::write(root.join("notes.txt"), "notes").unwrap();
        fs::canonicalize(root).unwrap()
    }

    #[test]
    fn destination_reads_a_folder_as_put_it_in_there() {
        let root = project("dest");
        let notes = root.join("notes.txt");
        let to = |typed| destination(&root, typed, Some(&notes));
        assert_eq!(to("src"), Ok(root.join("src/notes.txt")));
        assert_eq!(to("src/"), Ok(root.join("src/notes.txt")));
        assert_eq!(to("src/old.txt"), Ok(root.join("src/old.txt")));
        assert!(to("notes.txt").unwrap_err().contains("already taken"));
        assert!(to("missing/a.txt").unwrap_err().contains("does not exist"));
        assert!(to("missing/").unwrap_err().contains("does not exist"));
        assert!(to(" ").is_err());
        assert!(destination(&root, "src", None).is_err());
        assert!(destination(&root, "src/", None).is_err());
        assert_eq!(
            destination(&root, "src/new", None),
            Ok(root.join("src/new"))
        );
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn copy_keeps_the_mode_and_never_overwrites() {
        let root = project("copy");
        let from = root.join("notes.txt");
        fs::set_permissions(&from, fs::Permissions::from_mode(0o755)).unwrap();
        copy_file(&from, &root.join("b.txt")).unwrap();
        assert_eq!(fs::read_to_string(root.join("b.txt")).unwrap(), "notes");
        let mode = fs::metadata(root.join("b.txt"))
            .unwrap()
            .permissions()
            .mode();
        assert_eq!(mode & 0o777, 0o755);
        assert!(copy_file(&from, &root.join("src/main.rs")).is_err());
        assert_eq!(
            fs::read_to_string(root.join("src/main.rs")).unwrap(),
            "main"
        );
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn a_folder_cannot_move_into_itself() {
        let root = project("move");
        let src = root.join("src");
        assert!(move_item(&src, &src.join("deep")).is_err());
        move_item(&src, &root.join("lib")).unwrap();
        assert!(root.join("lib/main.rs").exists());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn deleting_a_link_keeps_what_it_points_at() {
        let root = project("delete");
        symlink(root.join("src"), root.join("link")).unwrap();
        delete_item(&root.join("link")).unwrap();
        assert!(root.join("src/main.rs").exists());
        delete_item(&root.join("src")).unwrap();
        assert!(!root.join("src").exists());
        assert!(root.join("notes.txt").exists());
        fs::remove_dir_all(root).unwrap();
    }
}
