use std::path::{Path, PathBuf};

use shared::{errors::Error, models::Track, types::SoundomeResult, utils::fs::sanitize_filename};
use std::fs;

pub mod playlist_writer;

/// Attempts to remove empty directories up the tree until a non-empty directory or base is reached.
/// This is used for cleanup after moving a track file (e.g., removing empty artist/album folders).
pub fn cleanup_empty_parent_dirs(file_path: &Path, base_library_dir: &str) -> SoundomeResult<()> {
    let base_path = PathBuf::from(base_library_dir);
    let mut current = file_path.parent().map(|p| p.to_path_buf());

    while let Some(parent_dir) = current {
        // Stop if we've exited the base library directory (safety check)
        if !parent_dir.starts_with(&base_path) || parent_dir == base_path {
            break;
        }

        // Try to remove the directory if it's empty
        match fs::remove_dir(&parent_dir) {
            Ok(_) => {
                tracing::debug!("Removed empty directory: {:?}", parent_dir);
                current = parent_dir.parent().map(|p| p.to_path_buf());
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                // Directory already gone, continue up
                current = parent_dir.parent().map(|p| p.to_path_buf());
            }
            Err(e) if e.kind() == std::io::ErrorKind::Other => {
                // ENOTEMPTY or other errors — directory not empty, stop here
                tracing::debug!(
                    "Directory not empty or error, stopping cleanup: {:?}",
                    parent_dir
                );
                break;
            }
            Err(e) => {
                // Log other errors but don't fail — cleanup is best-effort
                tracing::warn!("Could not remove directory {:?}: {}", parent_dir, e);
                break;
            }
        }
    }

    Ok(())
}

fn same_file(a: &Path, b: &Path) -> bool {
    a == b || matches!((a.canonicalize(), b.canonicalize()), (Ok(a), Ok(b)) if a == b)
}

/// Moves the track file to the organized library structure based on artist and album.
/// Updates the track's file_path to the new location.
/// A file that is already there belongs to another track and stays: this one is then
/// numbered, "Title (2).flac". Only `replaced`, the track's own previous file, is overwritten.
pub fn move_track_file(
    track: &mut Track,
    base_library_dir: &str,
    replaced: Option<&Path>,
) -> SoundomeResult<()> {
    tracing::info!("Moving track file: {:?}", track.file_path);

    let file_path = track
        .file_path
        .as_ref()
        .ok_or(Error::Custom("Track file path is missing".to_string()))?;

    // Extract the file extension from the old file path
    let file_extension = file_path
        .extension()
        .and_then(|ext| ext.to_str())
        .unwrap_or("mp3");

    let artist_folder_name = track
        .artists
        .first()
        .map(|artist| sanitize_filename(&artist.name))
        .unwrap_or("Unknown Artist".to_string());

    let album_folder_name = track
        .album
        .as_ref()
        .map(|album| sanitize_filename(&album.title))
        .unwrap_or("Unknown Album".to_string());

    let target_folder = PathBuf::from(base_library_dir)
        .join(artist_folder_name)
        .join(album_folder_name);

    fs::create_dir_all(&target_folder).map_err(|e| {
        Error::Custom(format!(
            "Failed to create library folder {:?}: {}",
            target_folder, e
        ))
    })?;

    let old_path = file_path.clone();

    // Name the file after the title, with the original extension.
    let title = sanitize_filename(&track.title);
    let free = |path: &PathBuf| {
        !path.exists() || same_file(path, &old_path) || replaced.is_some_and(|r| same_file(path, r))
    };
    let mut destination_path = target_folder.join(format!("{title}.{file_extension}"));
    let mut number = 2;
    while !free(&destination_path) {
        destination_path = target_folder.join(format!("{title} ({number}).{file_extension}"));
        number += 1;
    }

    if old_path == destination_path {
        tracing::debug!("File already at destination {:?}", destination_path);
        track.file_path = Some(destination_path);
        return Ok(());
    }

    fs::rename(&old_path, &destination_path)
        .map_err(|e| Error::Custom(format!("Failed to move file: {}", e)))?;
    tracing::info!("File moved successfully");
    track.file_path = Some(destination_path);

    // Best-effort cleanup: remove empty parent directories from the old location
    if let Err(e) = cleanup_empty_parent_dirs(&old_path, base_library_dir) {
        tracing::warn!("Cleanup of empty directories failed: {}", e);
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track(path: &Path) -> Track {
        serde_json::from_value(serde_json::json!({
            "id": null, "needs_validation": false, "validation_reason": null,
            "soundome_id": null, "title": "Ibiza", "artists": [], "album": null,
            "date": null, "genre": null, "cover": null, "duration": null,
            "track_number": null, "disc_number": null, "label": null,
            "file_path": path, "references": []
        }))
        .unwrap()
    }

    #[test]
    fn another_tracks_file_is_never_overwritten() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let library = root.join("library");
        let base = library.to_str().unwrap();
        fs::create_dir_all(&library).unwrap();
        let staged = |name: &str| {
            let path = root.join(name);
            fs::write(&path, name).unwrap();
            path
        };
        let read = |t: &Track| fs::read_to_string(t.file_path.as_ref().unwrap()).unwrap();

        let mut first = track(&staged("first.ogg"));
        move_track_file(&mut first, base, None).unwrap();
        let mut second = track(&staged("second.ogg"));
        move_track_file(&mut second, base, None).unwrap();
        assert_eq!(read(&first), "first.ogg");
        assert_eq!(read(&second), "second.ogg");

        // Filing it again keeps its number, and a better copy replaces only its own.
        let numbered = second.file_path.clone();
        move_track_file(&mut second, base, None).unwrap();
        assert_eq!(second.file_path, numbered);
        let mut better = track(&staged("better.ogg"));
        move_track_file(&mut better, base, first.file_path.as_deref()).unwrap();
        assert_eq!(better.file_path, first.file_path);
        assert_eq!(read(&better), "better.ogg");
        assert_eq!(read(&second), "second.ogg");
    }
}
