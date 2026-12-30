//! End-to-end tests of user interactions against the real `App` state machine:
//! boot the app with a test library and drive it with the same `Message`s the
//! views produce. No window is needed.

use std::path::PathBuf;

use nava::library::model::Track;
use nava::ui::{Message, Route, TrackAction};

/// The user's real-world scenario: two folders (Handel, Mozart) whose files are
/// tagged with a different performer on every track and no album tag — the tags
/// the scanner sees after the folder fallback are `album = folder`,
/// `album_artist = folder`, with the original performer kept as `artist`.
fn handel_mozart_library() -> Vec<Track> {
    let mut tracks = Vec::new();
    let mut id = 1u32;
    for folder in ["Handel", "Mozart"] {
        for movement in 1..=30u16 {
            let performer = format!("Performer {movement}");
            tracks.push(Track {
                id,
                path: PathBuf::from(format!("/music/{folder}/{folder} - Movement {movement:02}.mp3")),
                title: format!("Movement {movement:02}"),
                artist: performer.clone(),
                artists: vec![performer],
                album: folder.to_string(),
                album_artist: folder.to_string(),
                album_from_folder: true,
                genre: "Classical".into(),
                year: Some(1741),
                track_number: Some(movement),
                disc_number: None,
                duration: 180.0,
                sample_rate: Some(44_100),
                bitrate: Some(320),
                modified: 0,
                size: 0,
                added: u64::from(id),
                play_count: 0,
                last_played: None,
                loved: false,
            });
            id += 1;
        }
    }
    tracks
}

#[test]
fn clicking_a_song_plays_it_within_the_current_view() {
    // A data dir holding a library file with the Handel/Mozart fixture — exactly
    // what a previous scan would have persisted.
    let dir = std::env::temp_dir().join(format!("nava-click-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    // Edition 2024: changing the environment is `unsafe`.
    unsafe { std::env::set_var("NAVA_DATA_DIR", &dir) };

    let tracks = handel_mozart_library();
    let persisted = serde_json::json!({
        "version": 1,
        "tracks": tracks,
        "next_id": tracks.len() as u32 + 1,
        "playlists": [],
        "next_playlist_id": 1,
    });
    std::fs::write(dir.join("library.json"), serde_json::to_vec_pretty(&persisted).unwrap()).unwrap();
    std::fs::write(
        dir.join("settings.json"),
        br#"{"folders":[],"scan_on_startup":false,"onboarding_done":true,"restore_session":false}"#,
    )
    .unwrap();

    let (mut app, _task) = nava::ui::boot();
    assert_eq!(app.library.len(), 60);

    // The grouping fix: two folders are two albums by two artists, not sixty
    // one-track fragments.
    assert_eq!(
        app.library.indexes.albums.len(),
        2,
        "albums: {:?}",
        app.library.indexes.albums.iter().map(|a| (&a.title, &a.artist)).collect::<Vec<_>>()
    );
    assert_eq!(app.library.indexes.artists.len(), 2);

    // Navigate to Songs and click the 17th row, exactly as the view does.
    let _ = app.update(Message::Navigate(Route::Songs));
    let list = app.current_list_tracks();
    assert_eq!(list.len(), 60);
    let clicked = list[16];
    let _ = app.update(Message::Track(TrackAction::Play(clicked)));

    assert_eq!(app.player.current_track(), Some(clicked), "the clicked song must be the current one");
    assert_eq!(app.player.queue.len(), 60, "clicking a row must play the whole list from that row");
    assert!(app.player.playing, "clicking a row must start playback");
    assert!(app.current_track().is_some(), "the UI must be able to show which song plays");

    // Skip forward follows the on-screen order.
    let _ = app.update(Message::Next);
    assert_eq!(app.player.current_track(), Some(list[17]));

    let _ = std::fs::remove_dir_all(&dir);
}
