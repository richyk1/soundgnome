# Manual validation

When Soundome cannot confidently determine the correct metadata for a track, it saves the track to the database but flags it as `needs_validation = true`. The audio file is staged (downloaded but not yet moved to the library). Nothing is lost — the track just waits for your decision.

## Why tracks end up in the validation queue

| Reason | What it means |
|---|---|
| `metadata_partial_match` | Enrichment found a likely match but the similarity score was below the exact-match threshold. The metadata may be mostly correct but uncertain. |
| `metadata_no_match` | No enrichment provider returned any usable match. The track uses whatever metadata the source provided. |
| `soundcloud_drm_protected` | SoundCloud's API refused to provide a download URL. Soundome already tried an automatic fallback (downloading via a known Spotify metadata match through YouTube/YouTube Music) — this reason means that fallback was unavailable or also failed. No audio file has been staged yet. |

## Sorting them

Open **Data quality** in the web UI. It is one stack of cards, dealt in rounds of 20, and each card asks one question. Swipe right for yes and left for no, or use the buttons or arrow keys.

| Card | Yes | No |
|---|---|---|
| Same track? | Apply the match and add the track | Add it with its current details |
| Keep this track? (no match found) | Add it as it is, or with the details and audio of Spotify | Remove it |
| Same track? (blocked on SoundCloud; play both to compare) | Download this version | Show the next version, or remove the track after the last one |
| Same artist, album or track? | Merge them; tap a side to choose which one stays | Remember that they are different |
| Better version found | Use the artist's own file | Keep yours |
| Use the online name? | Rename it | Keep the current name |
| Add sure matches? | Add them all in a background task | Ask about them one by one |

**Later** sets a card aside. **Remove** deletes the track and its file, whatever the card asks; on a song you have twice it deletes every copy. It doesn't work on cards about artists or albums. **Undo** takes back up to five answers: an answer is only sent once five newer ones follow it, the next round starts, or you leave the page. **Edit** opens the full form. On a match card it is called **More**, and also lists the other candidates.

Suggestions are looked up in the background and saved, one track at a time because MusicBrainz allows one request per second and is often busy. The queue waits while a sync or download task runs. A lookup is only saved once every provider has answered; until then it is retried.

With an [AcoustID key](../getting-started/configuration.md#tagger), tracks are also recognized by how they sound, whatever their title says. The percentage combines how sure AcoustID is with how well the artist and title agree, so a mashup of a known song scores lower than the song itself.

### Auto approve

**Auto approve matches** under **Checks** in Tools adds tracks with their match when it is at least as certain as you choose: 85%, 90% or 95%. It starts with what is waiting and continues as new matches are found, at most once a minute and never during another task. After three matches of 90% or more in a row, a card offers to turn it on.

You are still asked when the length differs by more than 8 seconds, when either title names another version (a remix, an instrumental, a live recording), or when the recording is already in the library.

### Liked songs

A song you liked on Spotify or SoundCloud is added without asking, once it was looked up. It gets the details of a match that is at least 90% certain, or else keeps its own.

When SoundCloud blocks a song you liked, it is looked for on Spotify. With the same title, an artist in common and the same length it joins the [nightly downloads](spotify.md#nightly-downloads), and until then there is no card for it.

You are still asked when you may have the song already, when you disliked it here, or when Spotify doesn't clearly have it.

### Adding many at once

When at least five matches are 90% sure by sound, one card offers to add them all. A track is left out when its length differs by more than 8 seconds, when its title has words the match doesn't explain (an edit, a flip, a second song), or when the recording is already in the library.

### Approving a track

When you add a track, Soundome will:

1. Apply the chosen or edited metadata
2. Tag the staged audio file
3. Move the file to `<base_library_dir>/<Artist>/<Album>/<filename>`
4. Save the final track to the database
5. Remove the `needs_validation` flag

The track appears in your library.

### Matches

A match by name whose title says more than yours is left out: "Song (Someone Remix)" is not a match for "Song", nor the other way around. Using a match takes its title, artists, album and other details, and its cover when it has one. Otherwise the track keeps its own cover, or the picture of the YouTube video it came from.

### Listening

The play button on a card, and **Space**, start at the best part instead of the beginning: the loudest half minute, leaning towards the middle of the track, which is usually the chorus or the drop. Drag the bar in the player to hear the rest. A track that SoundCloud blocks starts at the beginning.

### Better audio from Spotify

Tracks in review that came from somewhere else are looked up on Spotify, one every 10 seconds or so. What it finds is compared with your file by sound, using the half minute that Spotify lets anyone hear. When it is the same recording, the card says **Keep and upgrade**: the track gets the title, artists, album and cover from Spotify right away, and its audio with the nightly downloads. If the download turns out not to be better, your file stays. A track with a match gets better audio the same way once you add it. Lossless files are left alone.

### Songs you have twice

A song with two files gets one card with both, and a play button for each. The better file is picked for you; tap the other one to keep that instead. **Keep the best** makes one entry of them: it keeps the playlists and links of both, and the sharper cover. **Keep both** leaves them as they are and doesn't ask again. **Remove both** deletes the song altogether, also from the library.

Copies with exactly the same audio are merged without asking, shortly after the second one arrives: only their tags or cover can differ. The entry in the library stays, or else the one with the most details. You are still asked when you liked one and disliked the other, and copies you chose to keep both stay.

### Better versions

Many artists on SoundCloud give away the original file of a song on Hypeddit. With `free_versions = true` under `[downloader]`, Soundome looks for that link behind the buy button and in the description of your SoundCloud tracks, once they are in the library. It downloads the file, and compares it by sound. When it is the same recording and the file is better, it replaces yours without asking; **Activity** lists which tracks got one. Another version of the song, like an extended mix, gets a card that plays both: **Use this one** or **Keep mine**. So does a file that is better on paper but lacks high tones yours has. The details, rating and playlists of the track stay.

Only pages whose steps can be skipped are used. That includes follows and reposts the artist asks for without making them optional, so the card links to their SoundCloud page. Pages that need an email address or a login are left alone. New tracks are looked up within minutes, at most one page every 20 to 60 seconds; tracks without a link again after 90 days.

### Removing a track

This works the same everywhere: here, in the library, with **Delete all disliked tracks** on the Liked page, and when you delete a playlist together with its tracks.

The links of a removed track are remembered, so syncing a playlist that still lists it doesn't download it again. To get it back, download its link on the **Download** page.

Removing a track permanently deletes its entry and its audio file, whether the file still waits in `general.temp_download_dir` or is already in `general.base_library_dir`. A library file that another track uses too is kept, and so is a file outside both folders.

## Keyboard shortcuts

| Key | Action |
|---|---|
| `→` | Yes |
| `←` | No |
| `↓` | Later |
| `↑` | Remove the track and its file, or every copy of it |
| `Z` | Undo |
| `E` | Edit the track, or see all options |
| `Space` | Listen |

## Fewer to sort

Enabling AI metadata cleanup ([guides/ai-metadata.md](ai-metadata.md)) before syncing SoundCloud content significantly reduces the number of `metadata_no_match` tracks in the queue.

## API reference

| Method | Path | Description |
|---|---|---|
| `GET` | `/api/validations` | List all pending tracks |
| `GET` | `/api/validations/page` | One page of a group: `group` (`possible`, `no_match`, `blocked`), `search`, `after` (last id of the previous page), `limit` |
| `PATCH` | `/api/validations/:id` | Approve: apply metadata patch and finalise |
| `DELETE` | `/api/validations/:id` | Reject: delete row and staged file |
| `GET` | `/api/validations/auto-approve` | The limit for approving matches unasked, and how many tracks it covers. `at` counts for another limit |
| `PUT` | `/api/validations/auto-approve` | Set the limit (`from`, 0.5 to 1) or turn it off (`null`); returns the task adding what is covered now |
| `GET` | `/api/validations/sure` | Matches certain enough to add together, and the task adding them if one runs |
| `POST` | `/api/validations/sure/approve` | Add these tracks (`ids`) with their match, in a background task |
| `POST` | `/api/validations/matches` | Saved candidates for several tracks (`ids`); moves missing ones to the front of the queue. `refresh: true` looks them up again |
| `GET` | `/api/validations/:id/matches` | Candidates for one track: saved ones, else a live lookup |
| `GET` | `/api/validations/:id/versions` | Where a blocked track can be downloaded instead: Spotify, YouTube Music and YouTube |
