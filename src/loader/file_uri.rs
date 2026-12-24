//! Paths as `file:` URIs, on Unix and on Windows.

/// The path syntax a `file:` URI is converted from and to (RFC 8089).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum FileUri {
    /// `/dir/file`
    #[cfg_attr(
        all(windows, not(test)),
        expect(dead_code, reason = "converted by tests only")
    )]
    Unix,
    /// `C:\\dir\\file` and `\\\\server\\share\\file`
    #[cfg_attr(
        not(any(windows, test)),
        expect(dead_code, reason = "converted by tests only")
    )]
    Windows,
}

impl FileUri {
    /// The syntax of this system.
    #[cfg(windows)]
    pub(super) const HERE: Self = Self::Windows;
    /// The syntax of this system.
    #[cfg(not(windows))]
    pub(super) const HERE: Self = Self::Unix;

    /// The `file:` URI of an absolute path, percent-encoded.
    pub(super) fn uri_of(self, path: &str) -> String {
        match self {
            Self::Unix => format!("file://{}", Self::encode(path)),
            Self::Windows => {
                let path = path.replace('\\', "/");
                if let Some(share) = path.strip_prefix("//") {
                    return format!("file://{}", Self::encode(share));
                }
                // The colon of a drive letter stays as it is.
                match path.split_once(':') {
                    Some((drive, rest)) => format!("file:///{drive}:{}", Self::encode(rest)),
                    None => format!("file://{}", Self::encode(&path)),
                }
            }
        }
    }

    /// The path a `file:` URI names: `file:///path`, `file://localhost/path`
    /// or, as Java programs write it, `file:/path`. None for anything else.
    pub(super) fn path_of(self, uri: &str) -> Option<String> {
        let rest = uri.strip_prefix("file:")?;
        let (host, path) = match rest.strip_prefix("//") {
            Some(rest) => rest.split_at(rest.find('/')?),
            None if rest.starts_with('/') => ("", rest),
            None => return None,
        };
        let path = Self::decode(path)?;
        let local = matches!(host, "" | "localhost");
        match self {
            Self::Unix => local.then_some(path),
            Self::Windows if local => Some(path[1..].replace('/', "\\")),
            Self::Windows => Some(format!(
                "\\\\{}{}",
                Self::decode(host)?,
                path.replace('/', "\\")
            )),
        }
    }

    fn encode(path: &str) -> String {
        path.bytes()
            .map(|byte| match byte {
                b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' | b'/' => {
                    char::from(byte).to_string()
                }
                other => format!("%{other:02X}"),
            })
            .collect()
    }

    fn decode(encoded: &str) -> Option<String> {
        let bytes = encoded.as_bytes();
        // bounded: one path.
        let mut decoded = Vec::with_capacity(bytes.len());
        let mut index = 0;
        while let Some(&byte) = bytes.get(index) {
            if byte == b'%' {
                let hex = encoded.get(index + 1..index + 3)?;
                decoded.push(u8::from_str_radix(hex, 16).ok()?);
                index += 3;
            } else {
                decoded.push(byte);
                index += 1;
            }
        }
        String::from_utf8(decoded).ok()
    }
}

#[cfg(test)]
mod tests {
    use super::FileUri;

    #[test]
    fn paths_of_both_systems_round_trip() {
        for (syntax, path, uri) in [
            (
                FileUri::Unix,
                "/tmp/a b/o#1.ttl",
                "file:///tmp/a%20b/o%231.ttl",
            ),
            (FileUri::Windows, r"C:\a b\o.ttl", "file:///C:/a%20b/o.ttl"),
            (
                FileUri::Windows,
                r"\\srv\share\o.ttl",
                "file://srv/share/o.ttl",
            ),
        ] {
            assert_eq!(syntax.uri_of(path), uri);
            assert_eq!(syntax.path_of(uri).as_deref(), Some(path));
        }
    }

    #[test]
    fn other_spellings_of_a_file_uri_are_read() {
        for uri in ["file:/a/b", "file:///a/b", "file://localhost/a/b"] {
            assert_eq!(FileUri::Unix.path_of(uri).as_deref(), Some("/a/b"));
        }
        assert_eq!(
            FileUri::Windows.path_of("file:/C:/a").as_deref(),
            Some(r"C:\a")
        );
        for uri in [
            "http://a/b",
            "file:a",
            "file://host",
            "file://host/a",
            "file:///%zz",
        ] {
            assert_eq!(FileUri::Unix.path_of(uri), None, "{uri}");
        }
    }
}
