//! Direct Spotify audio downloads via the SpotiRip Lossless CLI.
//!
//! SpotiRip uses the same Premium account blob that librespot stores and
//! downloads through PlayPlay (FLAC when offered, otherwise the best OGG/AAC).
//! Each download converts the current stored librespot credentials into
//! SpotiRip's `{username, data, device_id}` file so reconnects stay in sync.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Stdio;

use base64::{engine::general_purpose::STANDARD, Engine as _};
use config::Config;
use shared::{errors::Error, types::SoundomeResult};

use super::auth;

/// Credential file handed to SpotiRip, stored beside the librespot cache so
/// `auth::clear()` removes it along with the session.
const CREDENTIALS_FILE: &str = "spotirip_credentials.json";

fn credential_json(username: &str, auth_data: &[u8], device_id: &str) -> String {
    serde_json::json!({
        "username": username,
        "data": STANDARD.encode(auth_data),
        "device_id": device_id,
    })
    .to_string()
}

fn existing_device_id(path: &Path) -> Option<String> {
    let bytes = std::fs::read(path).ok()?;
    let value: serde_json::Value = serde_json::from_slice(&bytes).ok()?;
    let id = value.get("device_id")?.as_str()?;
    (id.len() == 40 && id.bytes().all(|b| b.is_ascii_hexdigit())).then(|| id.to_string())
}

fn generate_device_id() -> String {
    let bytes: [u8; 20] = rand::random();
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn prepare_credentials() -> SoundomeResult<PathBuf> {
    let credentials = auth::stored_credentials()?;
    let username = credentials.username.ok_or_else(|| {
        Error::Custom(
            "Stored Spotify credentials have no username. Reconnect Spotify in Tools → \
             Providers, then try again."
                .to_string(),
        )
    })?;

    let dir = auth::cache_dir();
    let path = dir.join(CREDENTIALS_FILE);
    let device_id = existing_device_id(&path).unwrap_or_else(generate_device_id);
    let json = credential_json(&username, &credentials.auth_data, &device_id);

    std::fs::create_dir_all(&dir)?;
    let tmp = dir.join(format!(
        "{CREDENTIALS_FILE}.{:016x}.tmp",
        rand::random::<u64>()
    ));

    let mut opts = std::fs::OpenOptions::new();
    opts.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }

    let write_result = (|| -> std::io::Result<()> {
        let mut file = opts.open(&tmp)?;
        file.write_all(json.as_bytes())?;
        Ok(())
    })();
    if let Err(e) = write_result {
        let _ = std::fs::remove_file(&tmp);
        return Err(e.into());
    }
    if let Err(e) = std::fs::rename(&tmp, &path) {
        let _ = std::fs::remove_file(&tmp);
        return Err(e.into());
    }
    Ok(path)
}

fn parse_completed_path(stdout: &str, tmp_dir: &Path) -> Option<PathBuf> {
    let raw = stdout
        .lines()
        .rev()
        .find_map(|line| line.strip_prefix("Audio completed: "))?
        .trim();
    if raw.is_empty() {
        return None;
    }
    let path = PathBuf::from(raw);
    (path.is_file() && path.starts_with(tmp_dir)).then_some(path)
}

fn binary_path() -> PathBuf {
    if let Some(path) = Config::get()
        .downloader
        .spotirip_binary
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        return PathBuf::from(path);
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let candidate = dir.join("spotirip-lossless");
            if candidate.is_file() {
                return candidate;
            }
        }
    }
    PathBuf::from("spotirip-lossless")
}

pub(super) async fn download(
    track_url: &str,
    file_name: &str,
    base_library_dir: &Path,
) -> SoundomeResult<PathBuf> {
    let credentials = prepare_credentials()?;

    std::fs::create_dir_all(base_library_dir)?;
    let root = std::fs::canonicalize(base_library_dir)?;
    let staging = root.join(format!(".spotirip-{:016x}", rand::random::<u64>()));
    std::fs::create_dir(&staging)?;

    let binary = binary_path();
    let output = tokio::process::Command::new(&binary)
        .arg("--credentials")
        .arg(&credentials)
        .arg("--output")
        .arg(&staging)
        .arg("--output-template")
        .arg("{title}.{ext}")
        .arg("--audio-quality")
        .arg("best")
        .arg(track_url)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .output()
        .await;

    let output = match output {
        Ok(output) => output,
        Err(e) => {
            let _ = std::fs::remove_dir_all(&staging);
            return Err(Error::Custom(format!(
                "Failed to run SpotiRip Lossless at {}: {e}. Run scripts/build-spotirip.sh or \
                 set downloader.spotirip_binary.",
                binary.display()
            )));
        }
    };

    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);

    if !output.status.success() {
        let _ = std::fs::remove_dir_all(&staging);
        let detail = if !stderr.trim().is_empty() {
            stderr.trim().to_string()
        } else if let Some(last) = stdout
            .lines()
            .rev()
            .map(str::trim)
            .find(|line| !line.is_empty())
        {
            last.to_string()
        } else {
            format!("process exited with {}", output.status)
        };
        return Err(Error::Custom(format!("SpotiRip Lossless failed: {detail}")));
    }

    let Some(src) = parse_completed_path(&stdout, &staging) else {
        let _ = std::fs::remove_dir_all(&staging);
        let last = stderr
            .lines()
            .rev()
            .chain(stdout.lines().rev())
            .map(str::trim)
            .find(|line| !line.is_empty())
            .unwrap_or("no output");
        return Err(Error::Custom(format!(
            "SpotiRip Lossless finished without a completed audio file: {last}"
        )));
    };

    let Some(ext) = src
        .extension()
        .and_then(|e| e.to_str())
        .filter(|e| !e.is_empty())
    else {
        let _ = std::fs::remove_dir_all(&staging);
        return Err(Error::Custom(
            "SpotiRip Lossless output has no file extension".to_string(),
        ));
    };

    let dest = base_library_dir.join(format!("{file_name}.{ext}"));
    let renamed = std::fs::rename(&src, &dest);
    let _ = std::fs::remove_dir_all(&staging);
    renamed?;
    Ok(dest)
}

#[cfg(test)]
mod tests {
    use super::credential_json;
    use super::parse_completed_path;
    use std::path::PathBuf;

    #[test]
    fn credential_json_encodes_data_and_keeps_three_keys() {
        let json = credential_json("alice", b"abc", "deadbeef");
        let value: serde_json::Value = serde_json::from_str(&json).unwrap();
        assert_eq!(value["username"], "alice");
        assert_eq!(value["data"], "YWJj");
        assert_eq!(value["device_id"], "deadbeef");
        let mut keys: Vec<String> = value.as_object().unwrap().keys().cloned().collect();
        keys.sort();
        assert_eq!(keys, ["data", "device_id", "username"]);
    }

    #[test]
    fn parse_completed_path_requires_last_line_under_tmp_dir() {
        let tmp_dir =
            std::env::temp_dir().join(format!("spotirip-unit-{:016x}", rand::random::<u64>()));
        std::fs::create_dir_all(&tmp_dir).unwrap();
        let inside = tmp_dir.join("song.flac");
        std::fs::write(&inside, b"x").unwrap();

        let stdout = format!(
            "Audio completed: {}\nprogress\nAudio completed: {}\n",
            tmp_dir.join("older.ogg").display(),
            inside.display()
        );
        assert_eq!(
            parse_completed_path(&stdout, &tmp_dir),
            Some(inside.clone())
        );

        let outside = tmp_dir.parent().unwrap().join(format!(
            "spotirip-outside-{:016x}.flac",
            rand::random::<u64>()
        ));
        std::fs::write(&outside, b"x").unwrap();
        let escaping = format!("Audio completed: {}\n", outside.display());
        assert_eq!(parse_completed_path(&escaping, &tmp_dir), None);

        assert_eq!(parse_completed_path("no marker here\n", &tmp_dir), None);

        let _ = std::fs::remove_file(&outside);
        let _ = std::fs::remove_dir_all(&tmp_dir);
    }

    #[test]
    fn parse_completed_path_returns_none_when_file_missing() {
        let tmp_dir = PathBuf::from("/tmp");
        let stdout = "Audio completed: /tmp/does-not-exist-spotirip.flac\n";
        assert_eq!(parse_completed_path(stdout, &tmp_dir), None);
    }
}
