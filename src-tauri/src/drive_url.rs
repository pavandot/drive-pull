use url::Url;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedDriveLink {
    pub id: String,
    pub resource_key: Option<String>,
    pub hint_is_folder: Option<bool>,
}

/// Parses any common Google Drive URL (folder, file, open?id=, uc?id=, mobile, u/N/)
/// or a raw Drive ID into its file/folder ID and optional resourcekey.
pub fn parse_drive_url(input: &str) -> Result<ParsedDriveLink, String> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return Err("Please paste a Google Drive link first.".to_string());
    }

    // Allow raw Drive IDs (alphanumeric, -, _, typically 15-64 chars)
    if !trimmed.contains('/') && !trimmed.contains(' ') && is_valid_drive_id(trimmed) {
        return Ok(ParsedDriveLink {
            id: trimmed.to_string(),
            resource_key: None,
            hint_is_folder: None,
        });
    }

    let normalized = if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
        trimmed.to_string()
    } else if trimmed.starts_with("drive.google.com") || trimmed.starts_with("docs.google.com") {
        format!("https://{trimmed}")
    } else {
        return Err(
            "That doesn't look like a Google Drive link. Please copy the full link from Google Drive."
                .to_string(),
        );
    };

    let parsed = Url::parse(&normalized).map_err(|_| {
        "That link looks incomplete. Please copy the full Google Drive URL and try again."
            .to_string()
    })?;

    let host = parsed.host_str().unwrap_or_default().to_ascii_lowercase();
    if host != "drive.google.com" && host != "docs.google.com" {
        return Err(
            "Please paste a Google Drive link (starting with drive.google.com).".to_string(),
        );
    }

    let resource_key = parsed
        .query_pairs()
        .find(|(k, _)| k.eq_ignore_ascii_case("resourcekey"))
        .map(|(_, v)| v.into_owned())
        .filter(|v| !v.is_empty());

    // 1. Check query ?id=<ID> (used by /open?id=..., /uc?id=..., /folderview?id=...)
    if let Some((_, id_val)) = parsed.query_pairs().find(|(k, _)| k == "id") {
        let id = id_val.trim();
        if is_valid_drive_id(id) {
            let hint_is_folder = if parsed.path().contains("folder") {
                Some(true)
            } else {
                None
            };
            return Ok(ParsedDriveLink {
                id: id.to_string(),
                resource_key,
                hint_is_folder,
            });
        }
    }

    // 2. Check path segments:
    //    /drive/folders/<ID>
    //    /drive/u/0/folders/<ID>
    //    /drive/mobile/folders/<ID>
    //    /file/d/<ID>/view
    //    /file/u/0/d/<ID>/view
    //    /document/d/<ID>/edit (etc.)
    let segments: Vec<&str> = parsed
        .path_segments()
        .map(|s| s.filter(|seg| !seg.is_empty()).collect())
        .unwrap_or_default();

    for i in 0..segments.len() {
        let seg = segments[i];
        if seg == "folders" {
            if let Some(next) = segments.get(i + 1) {
                if is_valid_drive_id(next) {
                    return Ok(ParsedDriveLink {
                        id: (*next).to_string(),
                        resource_key,
                        hint_is_folder: Some(true),
                    });
                }
            }
        } else if seg == "d" {
            if let Some(next) = segments.get(i + 1) {
                if is_valid_drive_id(next) {
                    return Ok(ParsedDriveLink {
                        id: (*next).to_string(),
                        resource_key,
                        hint_is_folder: Some(false),
                    });
                }
            }
        }
    }

    Err(
        "Couldn't find a Google Drive folder or file ID in that link. Please double-check the URL."
            .to_string(),
    )
}

fn is_valid_drive_id(s: &str) -> bool {
    let len = s.len();
    (10..=128).contains(&len)
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

/// Sanitizes a Google Drive folder or file name so it is 100% safe on Windows and POSIX filesystems.
pub fn sanitize_filename(name: &str) -> String {
    let mut cleaned: String = name
        .chars()
        .map(|c| match c {
            '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' => '_',
            c if c.is_control() => '_',
            _ => c,
        })
        .collect();

    // Windows strips/disallows trailing spaces and trailing dots
    cleaned = cleaned.trim().trim_end_matches(['.', ' ']).to_string();

    if cleaned.is_empty() {
        return "Google_Drive_Download".to_string();
    }

    // Avoid Windows reserved device names (CON, PRN, AUX, NUL, COM1-9, LPT1-9)
    let stem = cleaned.split('.').next().unwrap_or(&cleaned).to_ascii_uppercase();
    let is_reserved = matches!(
        stem.as_str(),
        "CON"
            | "PRN"
            | "AUX"
            | "NUL"
            | "COM1"
            | "COM2"
            | "COM3"
            | "COM4"
            | "COM5"
            | "COM6"
            | "COM7"
            | "COM8"
            | "COM9"
            | "LPT1"
            | "LPT2"
            | "LPT3"
            | "LPT4"
            | "LPT5"
            | "LPT6"
            | "LPT7"
            | "LPT8"
            | "LPT9"
    );
    if is_reserved {
        cleaned = format!("_{cleaned}");
    }

    // Keep path segment reasonable
    if cleaned.chars().count() > 140 {
        cleaned = cleaned.chars().take(140).collect::<String>().trim_end_matches(['.', ' ']).to_string();
    }

    cleaned
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_standard_folder_link() {
        let link = parse_drive_url("https://drive.google.com/drive/folders/1AbCdEfGhIjKlMnOpQrStUvWxYz?usp=sharing").unwrap();
        assert_eq!(link.id, "1AbCdEfGhIjKlMnOpQrStUvWxYz");
        assert_eq!(link.hint_is_folder, Some(true));
        assert_eq!(link.resource_key, None);
    }

    #[test]
    fn parses_multi_account_folder_with_resource_key() {
        let link = parse_drive_url(
            "https://drive.google.com/drive/u/2/folders/1AbCdEfGhIjKlMnOpQrSt?resourcekey=0-xyz123&usp=drive_link",
        )
        .unwrap();
        assert_eq!(link.id, "1AbCdEfGhIjKlMnOpQrSt");
        assert_eq!(link.resource_key.as_deref(), Some("0-xyz123"));
        assert_eq!(link.hint_is_folder, Some(true));
    }

    #[test]
    fn parses_file_link() {
        let link = parse_drive_url("https://drive.google.com/file/d/1XyZ_9876543210-abcDEF/view?usp=sharing").unwrap();
        assert_eq!(link.id, "1XyZ_9876543210-abcDEF");
        assert_eq!(link.hint_is_folder, Some(false));
    }

    #[test]
    fn parses_open_id_link() {
        let link = parse_drive_url("https://drive.google.com/open?id=1XyZ_9876543210-abcDEF").unwrap();
        assert_eq!(link.id, "1XyZ_9876543210-abcDEF");
    }

    #[test]
    fn rejects_non_drive_url() {
        assert!(parse_drive_url("https://example.com/folders/123456789012").is_err());
    }

    #[test]
    fn sanitizes_windows_unsafe_names() {
        assert_eq!(sanitize_filename("Wedding: Raw/Clips? "), "Wedding_ Raw_Clips_");
        assert_eq!(sanitize_filename("CON"), "_CON");
        assert_eq!(sanitize_filename("Event Footage..."), "Event Footage");
        assert_eq!(sanitize_filename("   "), "Google_Drive_Download");
    }
}
