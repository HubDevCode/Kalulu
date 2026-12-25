pub mod downloads;
pub mod local;

pub use downloads::{Downloads, State, disk_name};
pub use local::LocalFiles;

use kalulu_data::{Data, LocalAudio};
use kalulu_player::cache::Meta;
use kalulu_youtube::pages::Song;
use std::path::PathBuf;

/// Il file da suonare al posto della rete, da dare a [`kalulu_player::Online::new`].
pub fn find(data: &Data, song: &Song) -> Option<(Meta, PathBuf)> {
    let LocalAudio {
        path,
        mime_type,
        bitrate,
        duration_ms,
        loudness_db,
    } = data.local_audio(&song.id).ok()??;
    let meta = Meta {
        title: song.title.clone(),
        author: artists(song),
        duration_ms,
        loudness_db,
        mime_type,
        bitrate,
        len: path.metadata().ok()?.len(),
        ..Default::default()
    };
    Some((meta, path))
}

fn artists(song: &Song) -> String {
    let names: Vec<&str> = song.artists.iter().map(|a| a.name.as_str()).collect();
    names.join(", ")
}
