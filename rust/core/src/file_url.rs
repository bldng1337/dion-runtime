use std::path::PathBuf;

/// The local path of a `file://` location, or `None` for anything else.
///
/// Hosts send `file://` followed by a raw native path (Dion's `File.fileURL`,
/// e.g. `file://C:\dir\a.apk`), so the path is deliberately not
/// percent-decoded: a literal `%` in a file name must survive. The standard
/// Windows form `file:///C:/dir/a.apk` is accepted as well.
///
/// UNC (`file:////host/share`) and device (`\\?\`, `\\.\`) paths are
/// refused: reading one makes Windows connect to, and authenticate against,
/// whatever host the location names.
pub fn path_from_file_url(location: &str) -> Option<PathBuf> {
    let path = location.strip_prefix("file://")?;
    let path = if cfg!(windows) {
        strip_slash_before_drive(path)
    } else {
        path
    };
    let network_or_device = ["//", r"\\", r"/\", r"\/"]
        .iter()
        .any(|prefix| path.starts_with(prefix));
    if network_or_device {
        return None;
    }
    Some(PathBuf::from(path))
}

/// Whether `location` is an http(s) URL. Locations handed out by a remote
/// repository must be: a repository must not point installs at local files.
pub fn is_remote_url(location: &str) -> bool {
    let lower = location.get(..8).unwrap_or(location).to_ascii_lowercase();
    lower.starts_with("https://") || lower.starts_with("http://")
}

fn strip_slash_before_drive(path: &str) -> &str {
    match path.as_bytes() {
        [b'/', drive, b':', ..] if drive.is_ascii_alphabetic() => &path[1..],
        _ => path,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_file_urls_have_a_path() {
        assert_eq!(path_from_file_url("https://a.example/x"), None);
        assert!(path_from_file_url("file:///dir/a%20b.js").is_some());
    }

    #[test]
    fn network_and_device_paths_have_no_path() {
        assert_eq!(
            path_from_file_url("file:////attacker.example/share/p.js"),
            None
        );
        assert_eq!(
            path_from_file_url(r"file://\\attacker.example\share\p.js"),
            None
        );
        assert_eq!(path_from_file_url(r"file://\\?\C:\p.js"), None);
        assert_eq!(path_from_file_url(r"file://\\.\pipe\x"), None);
    }

    #[test]
    fn remote_urls() {
        assert!(is_remote_url("https://a.example/x.js"));
        assert!(is_remote_url("HTTP://a.example/x.js"));
        assert!(!is_remote_url("file:///C:/x.js"));
        assert!(!is_remote_url("C:/x.js"));
    }

    #[test]
    fn standard_windows_form_loses_its_leading_slash() {
        assert_eq!(strip_slash_before_drive("/C:/dir/a.js"), "C:/dir/a.js");
    }

    #[test]
    fn other_paths_are_left_alone() {
        assert_eq!(strip_slash_before_drive(r"C:\dir\a.js"), r"C:\dir\a.js");
        assert_eq!(strip_slash_before_drive("/home/a.js"), "/home/a.js");
    }
}
