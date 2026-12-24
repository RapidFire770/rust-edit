// Finding and installing a newer GitHub release. Network and disk work runs on
// a thread and reports back over a channel, so typing never waits for it.
// curl or wget does the download: this program has no TLS code of its own.

use std::fs;
use std::os::unix::fs::DirBuilderExt;
use std::os::unix::process::CommandExt;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::mpsc::{channel, Receiver};
use std::sync::LazyLock;

use directories::{BaseDirs, ProjectDirs};
use regex::Regex;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
const REPOSITORY: &str = env!("CARGO_PKG_REPOSITORY");

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Release {
    pub version: String,
    /// Archive name without `.tar.gz`. The archive unpacks to this folder.
    pub bundle: String,
}

#[derive(Debug)]
pub enum Outcome {
    /// `None` means no newer release has an archive for this computer.
    Checked(Result<Option<Release>, String>),
    Installed(Result<Release, String>),
}

pub fn releases_page() -> String {
    format!("{REPOSITORY}/releases")
}

/// True for the copy `install.sh` put in the home folder. A `cargo run` build
/// or one unpacked by hand is not replaced.
pub fn is_installed_copy() -> bool {
    let running = crate::fs_access::program_path();
    let installed = BaseDirs::new()
        .and_then(|dirs| fs::canonicalize(dirs.home_dir().join(".local/bin/rust-edit")).ok());
    installed.is_some() && installed.as_deref() == running
}

pub fn check() -> Receiver<Outcome> {
    in_background(|| Outcome::Checked(newest_release()))
}

pub fn install(release: Release) -> Receiver<Outcome> {
    in_background(|| Outcome::Installed(download_and_install(&release).map(|()| release)))
}

fn in_background(work: impl FnOnce() -> Outcome + Send + 'static) -> Receiver<Outcome> {
    let (tx, rx) = channel();
    std::thread::spawn(move || {
        // The receiver is gone when the editor quits first.
        let _ = tx.send(work());
    });
    rx
}

fn newest_release() -> Result<Option<Release>, String> {
    let api = REPOSITORY.replacen("github.com", "api.github.com/repos", 1);
    let reply = fetch(&format!("{api}/releases/latest"), Path::new("-"))?;
    parse_release(&reply, VERSION, env!("RUST_EDIT_TARGET"))
}

/// Read the version out of GitHub's JSON reply. A release whose archive for
/// `target` is not uploaded yet does not count as newer.
fn parse_release(reply: &str, current: &str, target: &str) -> Result<Option<Release>, String> {
    static TAG: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r#""tag_name"\s*:\s*"v(\d+\.\d+\.\d+)""#).unwrap());
    let version = TAG
        .captures(reply)
        .map(|found| found[1].to_string())
        .ok_or("GitHub sent a reply without a version number")?;
    let bundle = format!("rust-edit-{version}-{target}");
    let newer = version_numbers(&version) > version_numbers(current);
    Ok((newer && reply.contains(&format!("/{bundle}.tar.gz\"")))
        .then_some(Release { version, bundle }))
}

fn version_numbers(version: &str) -> Vec<u64> {
    version
        .split('.')
        .filter_map(|part| part.parse().ok())
        .collect()
}

fn download_and_install(release: &Release) -> Result<(), String> {
    let dirs = ProjectDirs::from("rs", "", "rust-edit").ok_or("No home folder")?;
    let cache = dirs.cache_dir();
    let in_cache = |err: std::io::Error| format!("{}: {err}", cache.display());
    fs::create_dir_all(cache).map_err(in_cache)?;
    // Held until this function returns, or until the editor quits.
    let lock = fs::File::create(cache.join("update.lock")).map_err(in_cache)?;
    lock.try_lock()
        .map_err(|_| "another rust-edit is updating right now")?;
    let dir = cache.join("update");
    // Quitting in the middle of an update leaves this folder behind.
    let _ = fs::remove_dir_all(&dir);
    let result = install_from(&dir, release);
    let _ = fs::remove_dir_all(&dir);
    result
}

fn install_from(dir: &Path, release: &Release) -> Result<(), String> {
    fs::DirBuilder::new()
        .mode(0o700)
        .create(dir)
        .map_err(|err| format!("{}: {err}", dir.display()))?;
    let Release { version, bundle } = release;
    let archive = dir.join("bundle.tar.gz");
    fetch(
        &format!("{REPOSITORY}/releases/download/v{version}/{bundle}.tar.gz"),
        &archive,
    )?;
    run(Command::new("tar")
        .arg("-xzf")
        .arg(&archive)
        .arg("-C")
        .arg(dir))?;
    run(Command::new(dir.join(bundle).join("install.sh")).arg("--update"))?;
    Ok(())
}

/// Download `url` into `out`, or return the text when `out` is `-`. Gives up
/// when the connection stalls, not after a fixed time, so a slow link can
/// still finish.
fn fetch(url: &str, out: &Path) -> Result<String, String> {
    let curl = run(Command::new("curl")
        .args(["-fsSL", "--proto", "=https", "--connect-timeout", "10"])
        .args(["--speed-limit", "1", "--speed-time", "30", "-o"])
        .arg(out)
        .arg(url));
    if curl != Err(not_found("curl")) {
        return curl;
    }
    let wget = run(Command::new("wget")
        .args(["-q", "-T", "30", "-O"])
        .arg(out)
        .arg(url));
    if wget == Err(not_found("wget")) {
        return Err("Updating needs curl or wget".to_string());
    }
    wget
}

fn not_found(program: &str) -> String {
    format!("{program} is not installed")
}

/// Run to the end and return stdout. The error is the program's own first
/// message. A process group of its own keeps an install going when the
/// terminal window is closed.
fn run(command: &mut Command) -> Result<String, String> {
    let program = Path::new(command.get_program())
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned();
    let output = command
        .stdin(Stdio::null())
        .process_group(0)
        .output()
        .map_err(|err| match err.kind() {
            std::io::ErrorKind::NotFound => not_found(&program),
            _ => format!("{program}: {err}"),
        })?;
    if output.status.success() {
        return Ok(String::from_utf8_lossy(&output.stdout).into_owned());
    }
    let stderr = String::from_utf8_lossy(&output.stderr);
    Err(match stderr.lines().find(|line| !line.trim().is_empty()) {
        Some(line) => line.to_string(),
        None => format!("{program} failed ({})", output.status),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const TARGET: &str = "x86_64-unknown-linux-gnu";

    fn reply(tag: &str, asset: &str) -> String {
        format!(
            r#"{{"tag_name": "{tag}", "body": "\"tag_name\": \"v9.9.9\"", "assets": [
            {{"browser_download_url": "https://github.com/x/y/releases/download/{tag}/{asset}"}}]}}"#
        )
    }

    fn offered(tag: &str, current: &str) -> Option<String> {
        let asset = format!("rust-edit-{}-{TARGET}.tar.gz", tag.trim_start_matches('v'));
        parse_release(&reply(tag, &asset), current, TARGET)
            .unwrap()
            .map(|release| release.version)
    }

    #[test]
    fn only_a_higher_version_is_offered() {
        assert_eq!(offered("v0.1.8", "0.1.7"), Some("0.1.8".into()));
        assert_eq!(offered("v0.1.10", "0.1.9"), Some("0.1.10".into()));
        assert_eq!(offered("v1.0.0", "0.9.9"), Some("1.0.0".into()));
        assert_eq!(offered("v0.1.7", "0.1.7"), None);
        assert_eq!(offered("v0.1.9", "0.1.10"), None);
    }

    #[test]
    fn a_release_without_an_archive_for_this_computer_is_not_offered() {
        let other = reply("v0.2.0", "rust-edit-0.2.0-aarch64-unknown-linux-gnu.tar.gz");
        assert_eq!(parse_release(&other, "0.1.7", TARGET), Ok(None));
    }

    #[test]
    fn a_reply_without_a_plain_version_is_an_error() {
        assert!(parse_release("{}", "0.1.7", TARGET).is_err());
        let odd = reply("v0.2.0/../x", "a.tar.gz");
        assert!(parse_release(&odd, "0.1.7", TARGET).is_err());
    }

    #[test]
    fn run_reports_the_programs_first_error_line() {
        let failed = run(Command::new("sh").args(["-c", "echo; echo no room >&2; exit 3"]));
        assert_eq!(failed, Err("no room".into()));
        assert_eq!(
            run(Command::new("sh").args(["-c", "echo hi"])),
            Ok("hi\n".into())
        );
        assert_eq!(
            run(&mut Command::new("rust-edit-no-such-program")),
            Err(not_found("rust-edit-no-such-program"))
        );
    }
}
