//! Host folders bind-mounted into the manager for chat tools.

use std::collections::HashSet;
use std::path::{Component, Path, PathBuf};

/// How many host roots an instance can bind-mount. Compose wires a slot each, and the chart
/// refuses a longer list, so this is the number the manager and its deployment agree on.
pub const MAX_HOST_ROOTS: usize = 4;

/// Where compose bind-mounts the first host root inside the manager.
pub const CONTAINER_ROOT: &str = "/host";

/// Where compose bind-mounts each slot, in the order the environment names them.
pub const CONTAINER_ROOTS: [&str; MAX_HOST_ROOTS] = ["/host", "/host2", "/host3", "/host4"];

/// The environment variable naming the root in `index`.
pub fn root_variable(index: usize) -> String {
    match index {
        0 => "ZONE_HOST_ROOT".to_string(),
        other => format!("ZONE_HOST_ROOT_{}", other + 1),
    }
}

/// One host root and the path it is mounted at inside the manager.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Mount {
    pub host: PathBuf,
    pub container: &'static str,
}

/// Instance mapping from host paths the UI stores to paths the process can open.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HostMounts {
    pub roots: Vec<Mount>,
    pub in_container: bool,
}

/// Why a host path cannot be used as a folder on this instance.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MapError {
    Unset,
    Invalid,
    Outside,
    Missing,
}

/// `a`, `a or b`, `a, b or c`: the roots as a person reads them.
fn listed(paths: &[PathBuf]) -> String {
    let mut out = String::new();
    for (index, path) in paths.iter().enumerate() {
        if index > 0 {
            out.push_str(if index + 1 == paths.len() {
                " or "
            } else {
                ", "
            });
        }
        out.push_str(&path.display().to_string());
    }
    out
}

impl MapError {
    pub fn code(&self) -> &'static str {
        match self {
            Self::Unset => "host_root_unset",
            Self::Invalid => "invalid_path",
            Self::Outside => "outside_host_root",
            Self::Missing => "not_a_directory",
        }
    }

    pub fn message(&self, host_roots: &[PathBuf], host: &str) -> String {
        match self {
            Self::Unset => {
                "Set ZONE_HOST_ROOT to a host folder and recreate the manager so chats can see it."
                    .to_string()
            }
            Self::Invalid => "Each folder must be an absolute path without ..".to_string(),
            Self::Outside => match host_roots {
                [] => {
                    "Folder is outside ZONE_HOST_ROOT. Set ZONE_HOST_ROOT and recreate the manager."
                        .to_string()
                }
                [only] => format!(
                    "Folder must be under ZONE_HOST_ROOT ({}). Set ZONE_HOST_ROOT to a parent of this folder and recreate the manager.",
                    only.display()
                ),
                many => format!(
                    "Folder must be under one of the host roots ({}). Point a host root at a parent of this folder and recreate the manager.",
                    listed(many)
                ),
            },
            Self::Missing => format!("Not a directory: {host}"),
        }
    }
}

/// Collapse `.`, refuse `..`, and require an absolute path.
pub fn normalize(raw: &str) -> Result<PathBuf, MapError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(MapError::Invalid);
    }
    let path = Path::new(trimmed);
    if !path.is_absolute() {
        return Err(MapError::Invalid);
    }
    let mut out = PathBuf::new();
    for component in path.components() {
        match component {
            Component::RootDir => out.push(component),
            Component::Normal(name) => out.push(name),
            Component::CurDir => {}
            Component::Prefix(_) | Component::ParentDir => return Err(MapError::Invalid),
        }
    }
    if !out.is_absolute() {
        return Err(MapError::Invalid);
    }
    Ok(out)
}

impl HostMounts {
    pub fn from_env() -> Self {
        let roots = (0..MAX_HOST_ROOTS)
            .filter_map(|index| {
                let variable = root_variable(index);
                let raw = std::env::var(&variable).ok()?;
                let raw = raw.trim().to_string();
                if raw.is_empty() {
                    return None;
                }
                match normalize(&raw) {
                    Ok(host) => Some(Mount {
                        host,
                        container: CONTAINER_ROOTS[index],
                    }),
                    Err(_) => {
                        tracing::warn!(
                            variable,
                            path = raw,
                            "A host root must be an absolute path without ..; ignoring it"
                        );
                        None
                    }
                }
            })
            .collect();
        let in_container = matches!(
            std::env::var("ZONE_IN_CONTAINER")
                .ok()
                .as_deref()
                .map(str::trim)
                .map(str::to_ascii_lowercase)
                .as_deref(),
            Some("1" | "true" | "yes" | "on")
        );
        Self {
            roots,
            in_container,
        }
    }

    /// The host paths of every root, in the order the environment names them.
    pub fn host_roots(&self) -> Vec<PathBuf> {
        self.roots.iter().map(|mount| mount.host.clone()).collect()
    }

    /// The first root, which is what a placeholder and a one-root message read from.
    pub fn host_root(&self) -> Option<&Path> {
        self.roots.first().map(|mount| mount.host.as_path())
    }

    pub fn container_root(&self) -> Option<&'static str> {
        self.in_container.then_some(CONTAINER_ROOT)
    }

    /// Every path inside the manager a host root is mounted at.
    pub fn container_roots(&self) -> Vec<&'static str> {
        self.roots.iter().map(|mount| mount.container).collect()
    }

    /// Whether `path` already names a place inside one of those mounts.
    pub fn is_container_path(&self, path: &Path) -> bool {
        self.in_container
            && self
                .container_roots()
                .iter()
                .any(|root| path.starts_with(root))
    }

    pub fn ready(&self) -> bool {
        !self.in_container || !self.roots.is_empty()
    }

    pub fn hint(&self) -> String {
        if !self.in_container {
            return "Paths are used as they are on this machine.".to_string();
        }
        match self.roots.as_slice() {
            [] => "Set ZONE_HOST_ROOT to a host folder (often your home) and recreate the manager so chats can see it.".to_string(),
            [only] => format!(
                "Folders must live under {}. Recreate the manager after changing ZONE_HOST_ROOT.",
                only.host.display()
            ),
            _ => format!(
                "Folders must live under {}. Recreate the manager after changing the host roots.",
                listed(&self.host_roots())
            ),
        }
    }

    /// Host path the UI stores → path this process opens. The deepest root that holds the path
    /// wins, so a root nested inside another one maps through its own mount.
    pub fn map(&self, host: &str) -> Result<PathBuf, MapError> {
        let host = normalize(host)?;
        if !self.in_container {
            return Ok(host);
        }
        if self.roots.is_empty() {
            return Err(MapError::Unset);
        }
        let mut best: Option<(usize, PathBuf)> = None;
        for mount in &self.roots {
            let Ok(relative) = host.strip_prefix(&mount.host) else {
                continue;
            };
            let depth = mount.host.components().count();
            if best.as_ref().is_some_and(|(deepest, _)| *deepest >= depth) {
                continue;
            }
            let container = PathBuf::from(mount.container);
            let mapped = match relative.as_os_str().is_empty() {
                true => container,
                false => container.join(relative),
            };
            best = Some((depth, mapped));
        }
        best.map(|(_, mapped)| mapped).ok_or(MapError::Outside)
    }

    pub fn mapped_directory(&self, host: &str) -> Result<PathBuf, MapError> {
        let mapped = self.map(host)?;
        if mapped.is_dir() {
            Ok(mapped)
        } else {
            Err(MapError::Missing)
        }
    }

    /// First mapped folder that exists here, otherwise `fallback`.
    pub fn chat_cwd(&self, directories: &[String], fallback: PathBuf) -> PathBuf {
        for host in directories {
            if let Ok(mapped) = self.map(host)
                && mapped.is_dir()
            {
                return mapped;
            }
        }
        fallback
    }

    /// Normalize, map, and require each path to exist as a directory.
    pub fn validate(&self, directories: &[String]) -> Result<Vec<String>, (MapError, String)> {
        let mut out = Vec::new();
        let mut seen = HashSet::new();
        for raw in directories {
            let host = normalize(raw).map_err(|error| (error, raw.clone()))?;
            let key = host.to_string_lossy().into_owned();
            if !seen.insert(key.clone()) {
                continue;
            }
            self.mapped_directory(&key)
                .map_err(|error| (error, key.clone()))?;
            out.push(key);
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use tempfile::TempDir;

    fn container(roots: &[&str]) -> HostMounts {
        HostMounts {
            roots: roots
                .iter()
                .enumerate()
                .map(|(index, root)| Mount {
                    host: PathBuf::from(root),
                    container: CONTAINER_ROOTS[index],
                })
                .collect(),
            in_container: true,
        }
    }

    #[test]
    fn native_mapping_is_the_host_path() {
        let mounts = HostMounts::default();
        assert_eq!(
            mounts.map("/Users/jake/Local/jbs").unwrap(),
            PathBuf::from("/Users/jake/Local/jbs")
        );
    }

    #[test]
    fn container_mapping_strips_the_host_root() {
        let mounts = container(&["/Users/jake/Local"]);
        assert_eq!(
            mounts.map("/Users/jake/Local/jbs").unwrap(),
            PathBuf::from("/host/jbs")
        );
        assert_eq!(
            mounts.map("/Users/jake/Local").unwrap(),
            PathBuf::from("/host")
        );
        assert_eq!(
            mounts.map("/Users/jake/Local/").unwrap(),
            PathBuf::from("/host")
        );
    }

    #[test]
    fn a_later_root_maps_through_its_own_mount() {
        let mounts = container(&["/Users/jake/Local", "/Volumes/Work", "/etc/zone"]);
        assert_eq!(
            mounts.map("/Users/jake/Local/jbs").unwrap(),
            PathBuf::from("/host/jbs")
        );
        assert_eq!(
            mounts.map("/Volumes/Work/api").unwrap(),
            PathBuf::from("/host2/api")
        );
        assert_eq!(mounts.map("/etc/zone").unwrap(), PathBuf::from("/host3"));
        assert_eq!(mounts.map("/Volumes/Other"), Err(MapError::Outside));
    }

    #[test]
    fn the_deepest_root_holding_a_path_wins() {
        let mounts = container(&["/Users", "/Users/jake/Local"]);
        assert_eq!(
            mounts.map("/Users/jake/Local/jbs").unwrap(),
            PathBuf::from("/host2/jbs")
        );
        assert_eq!(
            mounts.map("/Users/other/code").unwrap(),
            PathBuf::from("/host/other/code")
        );
    }

    #[test]
    fn a_path_outside_the_host_root_is_refused() {
        let mounts = container(&["/Users/jake/Local"]);
        assert_eq!(mounts.map("/Users/jake/Other"), Err(MapError::Outside));
        assert_eq!(mounts.map("/Users/jake/Localish"), Err(MapError::Outside));
    }

    #[test]
    fn an_unset_host_root_in_a_container_cannot_map() {
        let mounts = HostMounts {
            roots: Vec::new(),
            in_container: true,
        };
        assert_eq!(mounts.map("/Users/jake/Local/jbs"), Err(MapError::Unset));
        assert!(!mounts.ready());
    }

    #[test]
    fn the_hint_names_every_root() {
        assert_eq!(
            container(&["/Users/jake/Local"]).hint(),
            "Folders must live under /Users/jake/Local. Recreate the manager after changing ZONE_HOST_ROOT."
        );
        assert_eq!(
            container(&["/Users/jake/Local", "/Volumes/Work", "/etc/zone"]).hint(),
            "Folders must live under /Users/jake/Local, /Volumes/Work or /etc/zone. Recreate the manager after changing the host roots."
        );
    }

    #[test]
    fn the_refusal_names_every_root() {
        let mounts = container(&["/Users/jake/Local", "/Volumes/Work"]);
        let message = MapError::Outside.message(&mounts.host_roots(), "/tmp/x");
        assert!(
            message.contains("/Users/jake/Local or /Volumes/Work"),
            "{message}"
        );
    }

    #[test]
    fn slots_name_the_environment_variables_compose_mounts() {
        assert_eq!(root_variable(0), "ZONE_HOST_ROOT");
        assert_eq!(root_variable(1), "ZONE_HOST_ROOT_2");
        assert_eq!(root_variable(MAX_HOST_ROOTS - 1), "ZONE_HOST_ROOT_4");
    }

    #[test]
    fn a_container_path_is_recognised_under_any_mount() {
        let mounts = container(&["/Users/jake/Local", "/Volumes/Work"]);
        assert!(mounts.is_container_path(Path::new("/host/jbs")));
        assert!(mounts.is_container_path(Path::new("/host2/api")));
        assert!(!mounts.is_container_path(Path::new("/host3/api")));
        assert!(!HostMounts::default().is_container_path(Path::new("/host/jbs")));
    }

    #[test]
    fn relative_and_parent_paths_are_invalid() {
        assert_eq!(normalize("Local/jbs"), Err(MapError::Invalid));
        assert_eq!(normalize("/Users/jake/../etc"), Err(MapError::Invalid));
        assert_eq!(normalize(""), Err(MapError::Invalid));
        assert_eq!(
            normalize("/Users/jake/./Local/jbs").unwrap(),
            PathBuf::from("/Users/jake/Local/jbs")
        );
    }

    #[test]
    fn validate_keeps_order_and_drops_duplicates() {
        let dir = TempDir::new().unwrap();
        let first = dir.path().join("one");
        let second = dir.path().join("two");
        fs::create_dir(&first).unwrap();
        fs::create_dir(&second).unwrap();
        let mounts = HostMounts::default();
        let first_s = first.to_string_lossy().into_owned();
        let second_s = second.to_string_lossy().into_owned();
        let saved = mounts
            .validate(&[format!("{first_s}/"), second_s.clone(), first_s.clone()])
            .unwrap();
        assert_eq!(saved, vec![first_s, second_s]);
    }

    #[test]
    fn validate_requires_a_directory_that_exists() {
        let dir = TempDir::new().unwrap();
        let missing = dir.path().join("gone");
        let mounts = HostMounts::default();
        let error = mounts
            .validate(&[missing.to_string_lossy().into_owned()])
            .unwrap_err();
        assert_eq!(error.0, MapError::Missing);
    }

    #[test]
    fn chat_cwd_picks_the_first_directory_that_exists() {
        let dir = TempDir::new().unwrap();
        let missing = dir.path().join("gone");
        let present = dir.path().join("here");
        fs::create_dir(&present).unwrap();
        let mounts = HostMounts::default();
        let cwd = mounts.chat_cwd(
            &[
                missing.to_string_lossy().into_owned(),
                present.to_string_lossy().into_owned(),
            ],
            PathBuf::from("/fallback"),
        );
        assert_eq!(cwd, present);
    }

    #[test]
    fn chat_cwd_falls_back_when_nothing_maps() {
        let mounts = HostMounts {
            roots: Vec::new(),
            in_container: true,
        };
        assert_eq!(
            mounts.chat_cwd(
                &["/Users/jake/Local/jbs".into()],
                PathBuf::from("/fallback")
            ),
            PathBuf::from("/fallback")
        );
    }
}
