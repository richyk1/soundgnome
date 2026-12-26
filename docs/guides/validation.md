# Manual validation

When Soundome cannot confidently determine the correct metadata for a track, it saves the track to the database but flags it as `needs_validation = true`. The audio file is staged (downloaded but not yet moved to the library). Nothing is lost — the track just waits for your decision.

## Why tracks end up in the validation queue

| Reason | What it means |
|---|---|
| `metadata_partial_match` | Enrichment found a likely match but the similarity score was below the exact-match threshold. The metadata may be mostly correct but uncertain. |
| `metadata_no_match` | No enrichment provider returned any usable match. The track uses whatever metadata the source provided. |
| `soundcloud_drm_protected` | SoundCloud's API refused to provide a download URL. Soundome already tried an automatic fallback (downloading via a known Spotify metadata match through YouTube/YouTube Music) — this reason means that fallback was unavailable or also failed. No audio file has been staged yet. |

## The Review tab

Open **Data quality** in the web UI; **Review** is the first tab. Each row shows the track as it was found, the best suggested match if there is one, and what that match would change. Choose one:

- **Use this match**: apply the suggested metadata and add the track to the library.
- **Keep as it is**: add it with its current metadata. Tracks without a suggestion show **Add to library** instead.
- **Edit**: correct the title, artists, album, genre, date, or track number, then save and add.
- **Remove**: discard the track.

Other candidates from the enabled metadata providers (MusicBrainz, Bandcamp, Spotify) can be expanded under the suggestion.

Suggestions are looked up in the background and saved, one track at a time because MusicBrainz allows one request per second and is often busy. Tracks on screen go first, and the queue waits while a sync or download task runs. A lookup is only saved once every provider has answered; until then it is retried. **Search again** drops the saved result, and changing a track's details or the enabled providers does so automatically.

With an [AcoustID key](../getting-started/configuration.md#tagger), tracks are also recognized by how they sound, whatever their title says. Tracks filed as **No match** are checked this way once, and move to **Possible match** if they are recognized. The percentage combines how sure AcoustID is with how well the artist and title agree, so a mashup of a known song scores lower than the song itself.

### Adding many at once

When matches are at least 90% sure by sound, **Look through and add** lists them with what each track is called now. Untick any that look wrong; the rest are added in a background task that can be stopped in Review or Activity. A track is left out of the list when its length differs by more than 8 seconds, when its title has words the match doesn't explain (an edit, a flip, a second song), or when the recording is already in the library.

### Resolving DRM-protected SoundCloud tracks

For tracks with reason `soundcloud_drm_protected`, there is no staged audio file yet. Click **Find on YouTube** to search YouTube Music and YouTube for matching audio. A list of results appears; click one to select it as the download source.

Alternatively, open **Edit** and paste any YouTube or YouTube Music URL into
the fallback URL field manually.

Once a source is selected, downloading it fetches the audio from that URL, tags it with the metadata in the form, moves it to the library, and clears the validation flag.

If a previously staged file is no longer present, approval automatically retries
the download from the track's saved `Provider` reference when available. If no
usable provider reference remains, the validation stays pending and the error
asks for a replacement URL; provide one in the **Edit** form and approve again.

### Approving a track

When you add a track, Soundome will:

1. Apply the chosen or edited metadata
2. Tag the staged audio file
3. Move the file to `<base_library_dir>/<Artist>/<Album>/<filename>`
4. Save the final track to the database
5. Remove the `needs_validation` flag

The track disappears from Review and appears in your library.

### Removing a track

Click **Remove** to permanently delete the database row and its staged audio file. Soundome removes audio only when its resolved path is under `general.temp_download_dir`; if a validation flag was placed on a file that remains in the library (for example, a scan-detected tag conflict), the library audio is preserved.

## Keyboard shortcuts

| Key | Action |
|---|---|
| `E` | Edit selected track |
| `Enter` | Save edits |
| `Esc` | Cancel edits |
| `Backspace` | Go back |

## Bulk workflow tips

When coming back to a large validation queue (e.g., after syncing a messy SoundCloud playlist), a practical order is:

1. **Filter by reason** — handle all `soundcloud_drm_protected` tracks first using the YouTube candidate flow, as they require a different action than metadata mismatches.
2. **Expand the other candidates** for `metadata_partial_match` tracks — most will have an obvious correct candidate.
3. **Edit manually** for `metadata_no_match` tracks — especially for very new or niche releases not yet in MusicBrainz.

Enabling AI metadata cleanup ([guides/ai-metadata.md](ai-metadata.md)) before syncing SoundCloud content significantly reduces the number of `metadata_no_match` tracks in the queue.

## API reference

| Method | Path | Description |
|---|---|---|
| `GET` | `/api/validations` | List all pending tracks |
| `GET` | `/api/validations/page` | One page of a group: `group` (`possible`, `no_match`, `blocked`), `search`, `after` (last id of the previous page), `limit` |
| `PATCH` | `/api/validations/:id` | Approve: apply metadata patch and finalise |
| `DELETE` | `/api/validations/:id` | Reject: delete row and staged file |
| `GET` | `/api/validations/sure` | Matches certain enough to add together, and the task adding them if one runs |
| `POST` | `/api/validations/sure/approve` | Add these tracks (`ids`) with their match, in a background task |
| `POST` | `/api/validations/matches` | Saved candidates for several tracks (`ids`); moves missing ones to the front of the queue. `refresh: true` looks them up again |
| `GET` | `/api/validations/:id/matches` | Candidates for one track: saved ones, else a live lookup |
| `GET` | `/api/validations/:id/youtube-candidates` | Search YouTube and YouTube Music for DRM fallback |
