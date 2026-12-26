//! Playlists of the connected account, as a TV shows them.

use serde_json::Value;
use shared::models::AccountPlaylist;

use super::auth::title_and_lines;

/// "Episodes for later", which holds podcasts.
const EPISODES: &str = "SE";
pub(super) const LIKED_MUSIC: &str = "LM";

/// Lines read "RichyK1" and "Playlist • 15K views • 343 tracks", or for Liked Music
/// just "Auto playlist • RichyK1 • 9 songs", which is how the account's own name is
/// known.
pub(super) fn playlists(tiles: &[Value]) -> Vec<AccountPlaylist> {
    let read: Vec<_> = tiles
        .iter()
        .filter_map(|tile| {
            let id = tile
                .pointer("/onSelectCommand/browseEndpoint/browseId")?
                .as_str()?
                .strip_prefix("VL")?;
            let (title, lines) = title_and_lines(tile)?;
            Some((id, title, lines, tile))
        })
        .filter(|(id, ..)| *id != EPISODES)
        .collect();
    let me = read
        .iter()
        .find(|(id, ..)| *id == LIKED_MUSIC)
        .and_then(|(_, _, lines, _)| Some(lines.first()?.split('•').nth(1)?.trim().to_string()));

    read.into_iter()
        .map(|(id, name, lines, tile)| {
            let owner = (lines.len() > 1).then(|| lines[0].clone());
            let own = owner.is_none() || owner == me;
            AccountPlaylist {
                url: format!("https://music.youtube.com/playlist?list={id}"),
                name,
                owner: owner.filter(|_| !own),
                own,
                track_count: lines.last().and_then(|line| track_count(line)),
                cover: tile
                    .pointer("/header/tileHeaderRenderer/thumbnail/thumbnails")
                    .and_then(Value::as_array)
                    .and_then(|sizes| sizes.last()?["url"].as_str())
                    .map(str::to_string),
            }
        })
        .collect()
}

/// "Playlist • 2.9M views • 2,378 tracks" has 2378.
fn track_count(line: &str) -> Option<i32> {
    let (count, _) = line.rsplit('•').next()?.trim().split_once(' ')?;
    count.replace([',', '.'], "").parse().ok()
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn tile(id: &str, title: &str, lines: &[&str]) -> Value {
        let lines: Vec<Value> = lines
            .iter()
            .map(|line| json!({ "lineRenderer": { "items": [{ "lineItemRenderer": { "text": { "simpleText": line } } }] } }))
            .collect();
        json!({
            "onSelectCommand": { "browseEndpoint": { "browseId": id } },
            "metadata": { "tileMetadataRenderer": { "title": { "simpleText": title }, "lines": lines } },
        })
    }

    #[test]
    fn tells_own_playlists_from_saved_ones() {
        let found = playlists(&[
            tile("VLLM", "Liked Music", &["Auto playlist • Me • 9 songs"]),
            tile(
                "VLPL1",
                "Mine",
                &["Me", "Playlist • 15K views • 343 tracks"],
            ),
            tile(
                "VLPL2",
                "Theirs",
                &["Hey Jase", "Playlist • 1.9M views • 1,922 tracks"],
            ),
            tile("VLSE", "Episodes for later", &["Auto playlist"]),
            tile("FEhistory", "History", &[]),
        ]);
        let found: Vec<_> = found
            .iter()
            .map(|p| (p.name.as_str(), p.own, p.owner.as_deref(), p.track_count))
            .collect();
        assert_eq!(
            found,
            [
                ("Liked Music", true, None, Some(9)),
                ("Mine", true, None, Some(343)),
                ("Theirs", false, Some("Hey Jase"), Some(1922)),
            ]
        );
    }
}
