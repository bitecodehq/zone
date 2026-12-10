//! Freshness of the console bundle the Tauri client embeds at compile time.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

const RELEASE: &str = "release";
const DEPENDENCIES: &str = "node_modules";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Verdict {
    Current,
    Warn(PathBuf),
    Fail(PathBuf),
}

/// Compare the bundle's `index.html` with the sources it was built from.
///
/// A stale bundle fails a release build and only warns in any other profile.
/// The path carried by the verdict is the most recently modified source.
pub fn verdict(profile: &str, index: &Path, sources: &[PathBuf]) -> Verdict {
    match outdated(index, sources) {
        None => Verdict::Current,
        Some(source) if profile == RELEASE => Verdict::Fail(source),
        Some(source) => Verdict::Warn(source),
    }
}

fn outdated(index: &Path, sources: &[PathBuf]) -> Option<PathBuf> {
    let built = modified(index)?;
    let mut newest = None;
    for source in sources {
        visit(source, &mut newest);
    }
    newest
        .filter(|(time, _)| *time > built)
        .map(|(_, path)| path)
}

fn modified(path: &Path) -> Option<SystemTime> {
    fs::metadata(path).ok()?.modified().ok()
}

fn visit(path: &Path, newest: &mut Option<(SystemTime, PathBuf)>) {
    if path.is_dir() {
        let Ok(entries) = fs::read_dir(path) else {
            return;
        };
        for entry in entries.flatten() {
            let name = entry.file_name();
            let name = name.to_string_lossy();
            if name.starts_with('.') || name == DEPENDENCIES {
                continue;
            }
            visit(&entry.path(), newest);
        }
        return;
    }
    let Some(time) = modified(path) else {
        return;
    };
    if newest.as_ref().is_none_or(|(latest, _)| time > *latest) {
        *newest = Some((time, path.to_path_buf()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs::File;
    use std::time::Duration;

    const DEBUG: &str = "debug";

    fn write(path: &Path, age: Duration) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, "content").unwrap();
        File::options()
            .write(true)
            .open(path)
            .unwrap()
            .set_modified(SystemTime::now() - age)
            .unwrap();
    }

    fn hours(count: u64) -> Duration {
        Duration::from_secs(count * 3600)
    }

    #[test]
    fn bundle_built_after_its_sources_is_current() {
        let root = tempfile::tempdir().unwrap();
        let index = root.path().join("bundle/index.html");
        let sources = root.path().join("src");
        write(&sources.join("App.tsx"), hours(2));
        write(&index, hours(1));

        assert_eq!(verdict(RELEASE, &index, &[sources]), Verdict::Current);
    }

    #[test]
    fn release_build_fails_on_a_source_newer_than_the_bundle() {
        let root = tempfile::tempdir().unwrap();
        let index = root.path().join("bundle/index.html");
        let sources = root.path().join("src");
        let page = sources.join("pages/Releases.tsx");
        write(&index, hours(2));
        write(&sources.join("App.tsx"), hours(3));
        write(&page, hours(1));

        assert_eq!(verdict(RELEASE, &index, &[sources]), Verdict::Fail(page));
    }

    #[test]
    fn other_profiles_only_warn_about_a_stale_bundle() {
        let root = tempfile::tempdir().unwrap();
        let index = root.path().join("bundle/index.html");
        let lockfile = root.path().join("bun.lock");
        write(&index, hours(2));
        write(&lockfile, hours(1));

        assert_eq!(
            verdict(DEBUG, &index, std::slice::from_ref(&lockfile)),
            Verdict::Warn(lockfile)
        );
    }

    #[test]
    fn reports_the_most_recently_modified_source() {
        let root = tempfile::tempdir().unwrap();
        let index = root.path().join("bundle/index.html");
        let sources = root.path().join("src");
        let lockfile = root.path().join("bun.lock");
        write(&index, hours(3));
        write(&sources.join("App.tsx"), hours(2));
        write(&lockfile, hours(1));

        assert_eq!(
            verdict(RELEASE, &index, &[sources, lockfile.clone()]),
            Verdict::Fail(lockfile)
        );
    }

    #[test]
    fn missing_bundle_is_never_stale() {
        let root = tempfile::tempdir().unwrap();
        let sources = root.path().join("src");
        write(&sources.join("App.tsx"), hours(1));

        assert_eq!(
            verdict(RELEASE, &root.path().join("bundle/index.html"), &[sources]),
            Verdict::Current
        );
    }

    #[test]
    fn installed_dependencies_and_hidden_files_are_not_sources() {
        let root = tempfile::tempdir().unwrap();
        let index = root.path().join("bundle/index.html");
        let sources = root.path().join("src");
        write(&sources.join("App.tsx"), hours(3));
        write(&index, hours(2));
        write(&sources.join("node_modules/react/index.js"), hours(1));
        write(&sources.join(".DS_Store"), hours(1));

        assert_eq!(verdict(RELEASE, &index, &[sources]), Verdict::Current);
    }
}
