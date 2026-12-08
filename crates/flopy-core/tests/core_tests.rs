use flopy_core::db::FlopyDatabase;
use flopy_core::innertube::auth;
use flopy_core::innertube::decipher::{PlayerJsDecipher, extract_functions};
use flopy_core::innertube::parsers::{
    parse_home_page, parse_lyrics_browse, parse_playlist_or_album, parse_search_page,
    upgrade_thumbnail_resolution,
};
use flopy_core::lyrics::{find_active_line_index, parse_lrc};
use flopy_core::models::{
    AccountSession, ArtistRef, CacheAudioMode, LyricsData, LyricsLine, LyricsProvider,
    LyricsSource, MediaItem, ProxyConfig, ProxyMode, RepeatMode, Track, UserPreferences,
};
use flopy_core::queue::PlaybackQueue;
use serde_json::json;

fn sample_track(id: &str, title: &str) -> Track {
    Track {
        id: id.to_string(),
        title: title.to_string(),
        artists: vec![ArtistRef {
            id: Some("UC1".to_string()),
            name: "Artist".to_string(),
        }],
        album: None,
        duration_seconds: Some(180),
        thumbnail_url: None,
        is_explicit: false,
        like_status: flopy_core::models::LikeStatus::None,
        playlist_id: None,
        set_video_id: None,
    }
}

#[test]
fn sapisidhash_and_transfer_token_work_deterministically() {
    let session = AccountSession {
        cookie_header: "SID=abc; SAPISID=test_sapisid_123; __Secure-3PAPISID=test_3p_456"
            .to_string(),
        data_sync_id: Some("page123||user456".to_string()),
        ..AccountSession::default()
    };

    let header = auth::build_authorization_header(&session, None, Some(1_700_000_000))
        .expect("auth header");
    assert!(header.contains("SAPISIDHASH 1700000000_"));
    assert!(header.contains("SAPISID3PHASH 1700000000_"));
    assert!(header.ends_with("_u"));
    assert_eq!(
        auth::extract_brand_page_id(session.data_sync_id.as_deref()),
        Some("page123".to_string())
    );

    let encoded = auth::encode_session_transfer_token(&session).expect("encode token");
    assert!(encoded.starts_with("FLOPYM1:"));
    let decoded = auth::decode_session_transfer_token(&encoded).expect("decode token");
    assert_eq!(decoded.cookie_header, session.cookie_header);
    assert_eq!(decoded.data_sync_id, session.data_sync_id);
}

#[tokio::test]
async fn quickjs_deciphers_sig_and_n_param() {
    let fake_base_js = r#"
        var Xh = {
            reverse: function(a) { a.reverse(); },
            swap: function(a, b) { var c = a[0]; a[0] = a[b % a.length]; a[b % a.length] = c; },
            splice: function(a, b) { a.splice(0, b); }
        };
        function Abc(a) {
            a = a.split("");
            Xh.swap(a, 1);
            Xh.reverse(a);
            return a.join("");
        }
        var c = "sig";
        c && e.set("sig", encodeURIComponent(Abc(decodeURIComponent(c))));
        function nWorker(a) {
            return a + "_ok";
        }
        var nArr = [nWorker];
        a.get("n") && (b = nArr[0](b), a.set("n", b));
    "#;

    let extracted = extract_functions(fake_base_js);
    assert_eq!(extracted.sig_function_name.as_deref(), Some("Abc"));
    assert_eq!(extracted.n_function_name.as_deref(), Some("nArr"));
    assert_eq!(extracted.n_array_index, Some(0));

    let decipher = PlayerJsDecipher::new();
    let sig = decipher
        .decipher_signature_from_script(
            extracted.sig_script_snippet.as_deref().unwrap(),
            "Abc",
            "abcd",
        )
        .await
        .expect("decipher sig");
    assert_eq!(sig, "dcab");

    let n_out = decipher
        .transform_n_from_script(
            extracted.n_script_snippet.as_deref().unwrap(),
            "nArr",
            "xyz",
            Some(0),
        )
        .await
        .expect("transform n");
    assert_eq!(n_out, "xyz_ok");
}

#[test]
fn parses_home_shelf_and_timed_lyrics() {
    let home_json = json!({
        "contents": {
            "singleColumnBrowseResultsRenderer": {
                "tabs": [{
                    "tabRenderer": {
                        "selected": true,
                        "content": {
                            "sectionListRenderer": {
                                "contents": [{
                                    "musicCarouselShelfRenderer": {
                                        "header": {
                                            "musicCarouselShelfBasicHeaderRenderer": {
                                                "title": { "runs": [{ "text": "Quick picks" }] }
                                            }
                                        },
                                        "contents": [{
                                            "musicResponsiveListItemRenderer": {
                                                "playlistItemData": { "videoId": "vid123" },
                                                "flexColumns": [
                                                    { "musicResponsiveListItemFlexColumnRenderer": { "text": { "runs": [{ "text": "Midnight City" }] } } },
                                                    { "musicResponsiveListItemFlexColumnRenderer": { "text": { "runs": [{ "text": "M83", "navigationEndpoint": { "browseEndpoint": { "browseId": "UC123" } } }, { "text": " • " }, { "text": "4:03" }] } } }
                                                ]
                                            }
                                        }]
                                    }
                                }]
                            }
                        }
                    }
                }]
            }
        }
    });

    let home = parse_home_page(&home_json);
    assert_eq!(home.sections.len(), 1);
    assert_eq!(home.sections[0].title, "Quick picks");
    match &home.sections[0].items[0] {
        MediaItem::Song { track } => {
            assert_eq!(track.id, "vid123");
            assert_eq!(track.title, "Midnight City");
            assert_eq!(track.artist_display(), "M83");
            assert_eq!(track.duration_seconds, Some(243));
        }
        _ => panic!("expected song item"),
    }

    let lyrics_json = json!({
        "contents": {
            "sectionListRenderer": {
                "contents": [{
                    "musicTimedLyricsRenderer": {
                        "timedLyricsData": [
                            { "lyricLine": "First line", "cueRange": { "startTimeMilliseconds": "1200", "endTimeMilliseconds": "4000" } },
                            { "lyricLine": "Second line", "cueRange": { "startTimeMilliseconds": "4200", "endTimeMilliseconds": "7500" } }
                        ],
                        "sourceMessage": { "runs": [{ "text": "Source: LyricFind" }] }
                    }
                }]
            }
        }
    });

    let lyrics = parse_lyrics_browse("vid123", &lyrics_json).expect("lyrics");
    assert_eq!(lyrics.source, LyricsSource::YtmTimed);
    assert_eq!(lyrics.lines.len(), 2);
    assert_eq!(lyrics.lines[0].start_time_ms, 1200);
    assert_eq!(lyrics.attribution.as_deref(), Some("Source: LyricFind"));
}

#[test]
fn lrc_parser_handles_multi_tags_and_active_lookup() {
    let raw = "[ti:Demo]\n[00:10.50][00:25.125]Chorus\n[00:05.0]Intro";
    let lines = parse_lrc(Some(raw));
    assert_eq!(lines.len(), 3);
    assert_eq!(lines[0].start_time_ms, 5_000);
    assert_eq!(lines[1].start_time_ms, 10_500);
    assert_eq!(lines[2].start_time_ms, 25_125);
    assert_eq!(find_active_line_index(&lines, 4_000), -1);
    assert_eq!(find_active_line_index(&lines, 12_000), 1);
    assert_eq!(find_active_line_index(&lines, 30_000), 2);
}

#[test]
fn sqlite_roundtrip_persists_all_entities() {
    let tmp = std::env::temp_dir().join(format!("flopy_test_{}.db", std::process::id()));
    let _ = std::fs::remove_file(&tmp);
    let db = FlopyDatabase::open_path(&tmp).expect("open db");

    let prefs = UserPreferences {
        proxy: ProxyConfig {
            mode: ProxyMode::Socks5,
            host: "127.0.0.1".to_string(),
            port: 1080,
            username: None,
            password: None,
        },
        ..UserPreferences::default()
    };
    db.save_preferences(&prefs).expect("save prefs");
    let loaded_prefs = db.get_preferences().expect("load prefs");
    assert_eq!(loaded_prefs.proxy.mode, ProxyMode::Socks5);
    assert_eq!(loaded_prefs.proxy.port, 1080);

    let track = sample_track("t1", "Song 1");
    assert!(db.toggle_like(&track).expect("like"));
    assert_eq!(db.get_liked_tracks().expect("liked").len(), 1);
    db.record_playback(&track).expect("history");
    assert_eq!(db.get_history(10).expect("get history").len(), 1);

    let pl_id = db.create_playlist("Chill", None).expect("create playlist");
    db.add_track_to_playlist(&pl_id, &track).expect("add track");
    assert_eq!(db.get_playlist_tracks(&pl_id).expect("tracks").len(), 1);

    db.cache_lyrics(&LyricsData {
        track_id: "t1".to_string(),
        lines: vec![LyricsLine {
            start_time_ms: 1000,
            end_time_ms: Some(2000),
            text: "Hello".to_string(),
        }],
        plain_text: Some("Hello".to_string()),
        source: LyricsSource::LrclibSynced,
        attribution: Some("LRCLIB".to_string()),
        is_instrumental: false,
        provider: Some(LyricsProvider::Lrclib),
    })
    .expect("cache lyrics");
    assert!(db.get_cached_lyrics("t1").expect("get lyrics").is_some());

    let ai_lyrics = LyricsData {
        track_id: "t1".to_string(),
        lines: vec![LyricsLine {
            start_time_ms: 1500,
            end_time_ms: Some(2500),
            text: "AI line".to_string(),
        }],
        plain_text: Some("AI line".to_string()),
        source: LyricsSource::WhisperAi,
        attribution: Some("AI · Whisper Small".to_string()),
        is_instrumental: false,
        provider: Some(LyricsProvider::WhisperAi),
    };
    db.cache_lyrics_for_provider(LyricsProvider::Lrclib, &db.get_cached_lyrics("t1").unwrap().unwrap())
        .expect("cache lrclib");
    db.cache_lyrics_for_provider(LyricsProvider::WhisperAi, &ai_lyrics)
        .expect("cache ai");
    let providers = db.list_cached_lyrics_providers("t1").expect("list providers");
    assert_eq!(providers.len(), 2);
    assert_eq!(
        db.get_cached_lyrics_for_provider("t1", LyricsProvider::Lrclib)
            .unwrap()
            .unwrap()
            .lines[0]
            .text,
        "Hello"
    );
    assert_eq!(
        db.get_cached_lyrics_for_provider("t1", LyricsProvider::WhisperAi)
            .unwrap()
            .unwrap()
            .lines[0]
            .text,
        "AI line"
    );

    drop(db);
    let _ = std::fs::remove_file(&tmp);
}

#[test]
fn playback_queue_shuffle_and_repeat_behave_correctly() {
    let mut q = PlaybackQueue::new();
    let tracks = vec![
        sample_track("1", "A"),
        sample_track("2", "B"),
        sample_track("3", "C"),
    ];
    q.set_queue(tracks, 1);
    assert_eq!(q.current_track().map(|t| t.id.as_str()), Some("2"));

    assert!(q.toggle_shuffle());
    assert_eq!(q.current_index(), 0);
    assert_eq!(q.current_track().map(|t| t.id.as_str()), Some("2"));

    assert!(!q.toggle_shuffle());
    assert_eq!(q.current_track().map(|t| t.id.as_str()), Some("2"));

    assert_eq!(q.cycle_repeat_mode(), RepeatMode::All);
    assert_eq!(q.cycle_repeat_mode(), RepeatMode::One);
    assert_eq!(
        q.advance_next(false).map(|t| t.id.as_str()),
        Some("2")
    );
}

#[test]
fn search_parser_unwraps_item_sections_and_filters_russian_composition() {
    let search_json = json!({
        "contents": {
            "tabbedSearchResultsRenderer": {
                "tabs": [{
                    "tabRenderer": {
                        "selected": true,
                        "content": {
                            "sectionListRenderer": {
                                "contents": [
                                    {
                                        "musicCardShelfRenderer": {
                                            "title": { "runs": [{ "text": "MEOVV" }] },
                                            "subtitle": { "runs": [{ "text": "Исполнитель • 20 млн" }] },
                                            "onTap": {
                                                "browseEndpoint": { "browseId": "UCI4WdEYwhO2h_NXd9mvrQlg" }
                                            }
                                        }
                                    },
                                    {
                                        "itemSectionRenderer": {
                                            "contents": [
                                                {
                                                    "musicResponsiveListItemRenderer": {
                                                        "playlistItemData": { "videoId": "9MRMEthyiOc" },
                                                        "flexColumns": [
                                                            { "musicResponsiveListItemFlexColumnRenderer": { "text": { "runs": [{ "text": "MEOW" }] } } },
                                                            { "musicResponsiveListItemFlexColumnRenderer": { "text": { "runs": [{ "text": "Композиция • Jerry Heil" }] } } }
                                                        ]
                                                    }
                                                },
                                                {
                                                    "musicResponsiveListItemRenderer": {
                                                        "flexColumns": [
                                                            { "musicResponsiveListItemFlexColumnRenderer": { "text": { "runs": [{ "text": "MEOVV" }] } } },
                                                            { "musicResponsiveListItemFlexColumnRenderer": { "text": { "runs": [{ "text": "Исполнитель" }] } } }
                                                        ],
                                                        "navigationEndpoint": {
                                                            "browseEndpoint": { "browseId": "UCI4WdEYwhO2h_NXd9mvrQlg" }
                                                        }
                                                    }
                                                }
                                            ]
                                        }
                                    }
                                ]
                            }
                        }
                    }
                }]
            }
        }
    });

    let page = parse_search_page(&search_json);
    assert_eq!(page.items.len(), 2);
    match &page.items[1] {
        MediaItem::Song { track } => {
            assert_eq!(track.id, "9MRMEthyiOc");
            assert_eq!(track.artist_display(), "Jerry Heil");
        }
        _ => panic!("expected song item"),
    }
}

#[test]
fn sqlite_listening_stats_and_resume_state_work() {
    let tmp = std::env::temp_dir().join(format!("flopy_stats_{}.db", std::process::id()));
    let _ = std::fs::remove_file(&tmp);
    let db = FlopyDatabase::open_path(&tmp).expect("open db");

    let t1 = sample_track("s1", "Track One");
    let t2 = sample_track("s2", "Track Two");
    db.record_play_start(&t1).expect("start t1");
    db.record_listening_ms(&t1, 45_000, 45_000).expect("listen t1");
    db.record_play_start(&t2).expect("start t2");
    db.record_listening_ms(&t2, 12_000, 12_000).expect("listen t2");

    let stats = db.get_listening_stats(0, 0, 0).expect("stats");
    assert_eq!(stats.all_time_ms, 57_000);
    assert_eq!(stats.total_plays, 2);
    assert_eq!(stats.favorite_track.as_ref().map(|f| f.track.id.as_str()), Some("s1"));

    let last = db.get_last_playback_state().expect("last").expect("some last");
    assert_eq!(last.track.id, "s2");
    assert_eq!(last.position_ms, 12_000);

    assert!(db.set_like(&t1, true).expect("set like true"));
    assert!(db.is_liked("s1").expect("is liked"));
    assert!(!db.set_like(&t1, false).expect("set like false"));
    assert!(!db.is_liked("s1").expect("is unliked"));

    drop(db);
    let _ = std::fs::remove_file(&tmp);
}

#[test]
fn album_parser_inherits_strapline_artists_and_queue_moves() {
    let album_json = json!({
        "contents": {
            "twoColumnBrowseResultsRenderer": {
                "tabs": [{
                    "tabRenderer": {
                        "content": {
                            "sectionListRenderer": {
                                "contents": [{
                                    "musicResponsiveHeaderRenderer": {
                                        "title": { "runs": [{ "text": "digital.castle" }] },
                                        "subtitle": { "runs": [{ "text": "Альбом • 2026" }] },
                                        "straplineTextOne": {
                                            "runs": [{
                                                "text": "nyan.mp3",
                                                "navigationEndpoint": {
                                                    "browseEndpoint": { "browseId": "UCdPx31GN-c1IdewOTxEfwew" }
                                                }
                                            }]
                                        }
                                    }
                                }]
                            }
                        }
                    }
                }],
                "secondaryContents": {
                    "sectionListRenderer": {
                        "contents": [{
                            "musicShelfRenderer": {
                                "contents": [{
                                    "musicResponsiveListItemRenderer": {
                                        "flexColumns": [
                                            {
                                                "musicResponsiveListItemFlexColumnRenderer": {
                                                    "text": {
                                                        "runs": [{
                                                            "text": "бездомный король",
                                                            "navigationEndpoint": {
                                                                "watchEndpoint": { "videoId": "lle5k70To1k" }
                                                            }
                                                        }]
                                                    }
                                                }
                                            },
                                            { "musicResponsiveListItemFlexColumnRenderer": { "text": {} } }
                                        ]
                                    }
                                }]
                            }
                        }]
                    }
                }
            }
        }
    });

    let detail = parse_playlist_or_album("MPREb_0hWHih4RKlT", &album_json);
    assert_eq!(detail.artists.len(), 1);
    assert_eq!(detail.artists[0].name, "nyan.mp3");
    assert_eq!(detail.tracks.len(), 1);
    assert_eq!(detail.tracks[0].artist_display(), "nyan.mp3");
    assert_eq!(detail.tracks[0].artists[0].id.as_deref(), Some("UCdPx31GN-c1IdewOTxEfwew"));

    let mut q = PlaybackQueue::new();
    q.set_queue(vec![sample_track("a", "A"), sample_track("b", "B"), sample_track("c", "C")], 0);
    assert!(q.move_item(2, 0));
    assert_eq!(q.current_index(), 1);
    assert_eq!(q.tracks().iter().map(|t| t.id.as_str()).collect::<Vec<_>>(), vec!["c", "a", "b"]);
}

#[test]
fn thumbnail_resolution_upgrades_protocol_relative_and_ytimg() {
    assert_eq!(
        upgrade_thumbnail_resolution("//lh3.googleusercontent.com/abc=w120-h120-l90-rj"),
        "https://lh3.googleusercontent.com/abc=w1000-h1000-l95-rj"
    );
    assert_eq!(
        upgrade_thumbnail_resolution("https://yt3.ggpht.com/xyz=s60-c-k-c0x00ffffff-no-rj"),
        "https://yt3.ggpht.com/xyz=s1000-c-k-c0x00ffffff-no-rj"
    );
    assert_eq!(
        upgrade_thumbnail_resolution("https://i.ytimg.com/vi/abc123/mqdefault.jpg"),
        "https://i.ytimg.com/vi/abc123/hqdefault.jpg"
    );
    let defs = UserPreferences::default();
    assert_eq!(defs.cache_audio_mode, CacheAudioMode::Off);
    assert!(!defs.cache_configured);
    assert!(!defs.prefetch_clips);
    assert!(defs.cache_lyrics);
}

#[test]
fn eq_presets_and_legacy_preferences_deserialize_cleanly() {
    let legacy_json = r##"{
        "language": "RU",
        "contentLanguage": "ru",
        "contentCountry": "RU",
        "themeMode": "DARK",
        "paletteSource": "DYNAMIC_ALBUM_ART",
        "customSeedHex": "#7C5CFF",
        "surfaceStyle": "MATERIAL3_EXPRESSIVE",
        "windowMica": true,
        "audioQuality": "HIGH",
        "volumeNormalization": true,
        "closeToTray": false,
        "launchAnimation": true,
        "discordOrSmtc": true,
        "cacheMaxMb": 512,
        "eq": { "enabled": true, "preset": "BASS", "bandsDb": [5.0, 3.0, 0.0, 1.0, 2.0], "bassBoost": 0.5, "speed": 1.0 },
        "proxy": { "mode": "SYSTEM", "host": "", "port": 8080 }
    }"##;
    let parsed: UserPreferences = serde_json::from_str(legacy_json).expect("legacy prefs");
    assert_eq!(parsed.eq.reverb_amount, 0.0);
    assert_eq!(parsed.eq.spatial_width, 0.0);
    assert_eq!(parsed.crossfade_seconds, 0);
    assert!(parsed.gapless_enabled);
    assert!(parsed.custom_eq_presets.is_empty());

    let mut next = parsed;
    next.eq.reverb_amount = 0.45;
    next.eq.spatial_width = 0.6;
    next.custom_eq_presets.push(flopy_core::models::CustomEqPreset {
        id: "custom_1".to_string(),
        name: "Studio Wide".to_string(),
        bands_db: [2.0, 1.0, 0.0, 2.0, 3.0],
        bass_boost: 0.35,
        reverb_amount: 0.45,
        spatial_width: 0.6,
        speed: 1.0,
    });
    let encoded = serde_json::to_string(&next).expect("serialize");
    let decoded: UserPreferences = serde_json::from_str(&encoded).expect("roundtrip");
    assert_eq!(decoded.custom_eq_presets.len(), 1);
    assert_eq!(decoded.custom_eq_presets[0].name, "Studio Wide");
    assert!((decoded.eq.reverb_amount - 0.45).abs() < 1e-5);
}

#[test]
fn sync_bundle_merges_presets_and_playlists_without_duplicates() {
    let unique = format!(
        "flopy_sync_test_{}_{}.sqlite",
        std::process::id(),
        flopy_core::db::now_epoch_ms()
    );
    let tmp_a = std::env::temp_dir().join(format!("a_{unique}"));
    let tmp_b = std::env::temp_dir().join(format!("b_{unique}"));

    let db_a = FlopyDatabase::open_path(&tmp_a).expect("open db_a");
    let db_b = FlopyDatabase::open_path(&tmp_b).expect("open db_b");

    let mut prefs_a = UserPreferences::default();
    prefs_a.crossfade_seconds = 5;
    prefs_a.eq.reverb_amount = 0.4;
    prefs_a.custom_eq_presets.push(flopy_core::models::CustomEqPreset {
        id: "p_a".to_string(),
        name: "Night Club".to_string(),
        bands_db: [3.0, 1.5, 0.0, 2.0, 2.5],
        bass_boost: 0.5,
        reverb_amount: 0.4,
        spatial_width: 0.3,
        speed: 1.0,
    });
    db_a.save_preferences(&prefs_a).expect("save prefs_a");

    let pl_a = db_a.create_playlist("Roadtrip", Some("LAN test")).expect("pl_a");
    let t1 = sample_track("t1", "Song One");
    let t2 = sample_track("t2", "Song Two");
    db_a.add_track_to_playlist(&pl_a, &t1).expect("add t1");
    db_a.add_track_to_playlist(&pl_a, &t2).expect("add t2");

    let mut prefs_b = UserPreferences::default();
    prefs_b.download_dir = Some("C:\\LocalMusic".to_string());
    prefs_b.custom_eq_presets.push(flopy_core::models::CustomEqPreset {
        id: "p_b".to_string(),
        name: "Phone Flat".to_string(),
        bands_db: [0.0; 5],
        bass_boost: 0.0,
        reverb_amount: 0.0,
        spatial_width: 0.0,
        speed: 1.0,
    });
    db_b.save_preferences(&prefs_b).expect("save prefs_b");
    let pl_b = db_b.create_playlist("Roadtrip", None).expect("pl_b");
    db_b.add_track_to_playlist(&pl_b, &t1).expect("add t1 to b");

    let bundle = flopy_core::sync::export_sync_bundle(&db_a).expect("export");
    let summary = flopy_core::sync::import_sync_bundle(&db_b, &bundle).expect("import");

    assert_eq!(summary.added_tracks, 1);
    assert_eq!(summary.presets_count, 2);

    let merged_b = db_b.get_preferences().expect("read merged prefs");
    assert_eq!(merged_b.crossfade_seconds, 5);
    assert_eq!(merged_b.download_dir.as_deref(), Some("C:\\LocalMusic"));
    assert_eq!(merged_b.custom_eq_presets.len(), 2);

    let tracks_b = db_b.get_playlist_tracks(&pl_b).expect("read playlist tracks");
    assert_eq!(tracks_b.len(), 2);

    drop(db_a);
    drop(db_b);
    let _ = std::fs::remove_file(&tmp_a);
    let _ = std::fs::remove_file(&tmp_b);
}

#[tokio::test]
async fn lan_sync_handoff_and_bundle_loopback_work() {
    use std::sync::{Arc, Mutex};

    let unique = format!(
        "flopy_lan_{}_{}.sqlite",
        std::process::id(),
        flopy_core::db::now_epoch_ms()
    );
    let tmp_a = std::env::temp_dir().join(format!("lan_a_{unique}"));
    let tmp_b = std::env::temp_dir().join(format!("lan_b_{unique}"));

    let db_a = FlopyDatabase::open_path(&tmp_a).expect("open a");
    let db_b = FlopyDatabase::open_path(&tmp_b).expect("open b");
    let received_handoff: Arc<Mutex<Option<flopy_core::sync::SyncPlaybackPayload>>> =
        Arc::new(Mutex::new(None));
    let received_clone = received_handoff.clone();

    let handle = tokio::runtime::Handle::current();
    let sample_payload = flopy_core::sync::SyncPlaybackPayload {
        queue: vec![sample_track("vid1", "Live Sync Track")],
        current_index: 0,
        position_ms: 42_500,
        is_playing: true,
        queue_source: Some("Home".to_string()),
        sent_at_ms: flopy_core::db::now_epoch_ms(),
    };
    let snap_payload = sample_payload.clone();

    let svc_a = flopy_core::sync::LanSyncService::start(
        &handle,
        db_a.clone(),
        "dev_a".to_string(),
        "Desktop PC".to_string(),
        "desktop".to_string(),
        Arc::new(move || flopy_core::sync::SyncLocalSnapshot {
            current_track_title: Some("Live Sync Track".to_string()),
            current_artist: Some("Artist".to_string()),
            is_playing: true,
            playback: Some(snap_payload.clone()),
        }),
        Arc::new(|_| {}),
        Arc::new(|_| {}),
    )
    .expect("start svc_a");

    let svc_b = flopy_core::sync::LanSyncService::start(
        &handle,
        db_b.clone(),
        "dev_b".to_string(),
        "Android Phone".to_string(),
        "android".to_string(),
        Arc::new(|| flopy_core::sync::SyncLocalSnapshot::default()),
        Arc::new(move |payload| {
            *received_clone.lock().unwrap() = Some(payload);
        }),
        Arc::new(|_| {}),
    )
    .expect("start svc_b");

    let a_info = svc_a.local_info();
    let b_info = svc_b.local_info();

    let peer_a = svc_b.probe_peer("127.0.0.1", a_info.port).await.expect("probe A");
    assert_eq!(peer_a.device_id, "dev_a");
    let pulled = svc_b.pull_handoff("dev_a").await.expect("pull handoff").expect("some payload");
    assert_eq!(pulled.position_ms, 42_500);

    let _peer_b = svc_a.probe_peer("127.0.0.1", b_info.port).await.expect("probe B");
    svc_a.send_handoff("dev_b", sample_payload.clone()).await.expect("send handoff");
    tokio::time::sleep(std::time::Duration::from_millis(60)).await;
    let got = received_handoff.lock().unwrap().clone().expect("received handoff");
    assert_eq!(got.queue[0].id, "vid1");
    assert_eq!(got.position_ms, 42_500);

    drop(svc_a);
    drop(svc_b);
    drop(db_a);
    drop(db_b);
    let _ = std::fs::remove_file(&tmp_a);
    let _ = std::fs::remove_file(&tmp_b);
}
