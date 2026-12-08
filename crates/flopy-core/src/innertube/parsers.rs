use std::sync::OnceLock;

use regex::Regex;
use serde_json::Value;

use crate::models::{
    AlbumRef, ArtistDetail, ArtistRef, BrowseSection, HomePage, LyricsData, LyricsLine,
    LyricsProvider, LyricsSource, MediaItem, PlaylistDetail, SearchPage, Track,
};

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NextQueueResult {
    pub tracks: Vec<Track>,
    pub lyrics_browse_id: Option<String>,
    pub continuation: Option<String>,
    pub title: Option<String>,
}

#[derive(Debug, Clone)]
pub struct ParsedAdaptiveAudio {
    pub itag: i32,
    pub mime_type: String,
    pub bitrate_bps: u64,
    pub approx_duration_ms: Option<u64>,
    pub direct_url: Option<String>,
    pub signature_cipher: Option<String>,
    pub codec: String,
}

#[derive(Debug, Clone)]
pub struct ParsedProgressiveVideo {
    pub itag: i32,
    pub mime_type: String,
    pub quality_label: String,
    pub width: u32,
    pub height: u32,
    pub direct_url: Option<String>,
    pub signature_cipher: Option<String>,
}

#[derive(Debug, Clone)]
pub struct ParsedPlayerResult {
    pub video_id: String,
    pub client_name: String,
    pub playability_status: String,
    pub playability_reason: Option<String>,
    pub audio_formats: Vec<ParsedAdaptiveAudio>,
    pub video_formats: Vec<ParsedProgressiveVideo>,
    pub duration_ms: Option<u64>,
    pub expires_in_seconds: i64,
    pub loudness_db: Option<f64>,
    pub music_video_type: Option<String>,
}

#[derive(Debug, Clone)]
pub struct AccountProfileInfo {
    pub name: Option<String>,
    pub handle: Option<String>,
    pub avatar_url: Option<String>,
}

pub fn parse_home_page(root: &Value) -> HomePage {
    let single_col = path(
        root,
        &["contents", "singleColumnBrowseResultsRenderer", "tabs"],
    )
    .and_then(|v| v.as_array())
    .and_then(|tabs| tabs.first())
    .and_then(|t| path(t, &["tabRenderer", "content", "sectionListRenderer"]));

    let cont = path(root, &["continuationContents", "sectionListContinuation"]);

    let Some(section_list) = single_col.or(cont) else {
        return HomePage {
            sections: Vec::new(),
            continuation: None,
        };
    };

    let sections = section_list
        .get("contents")
        .and_then(|v| v.as_array())
        .map(|arr| arr.iter().filter_map(parse_section_entry).collect())
        .unwrap_or_default();

    HomePage {
        sections,
        continuation: extract_continuation(section_list),
    }
}

pub fn parse_search_page(root: &Value) -> SearchPage {
    if let Some(shelf_cont) = path(root, &["continuationContents", "musicShelfContinuation"]) {
        let items = shelf_cont
            .get("contents")
            .and_then(|v| v.as_array())
            .map(|arr| arr.iter().filter_map(parse_content_item).collect())
            .unwrap_or_default();
        return SearchPage {
            sections: Vec::new(),
            items,
            continuation: extract_continuation(shelf_cont),
        };
    }

    let sec_cont = path(root, &["continuationContents", "sectionListContinuation"]);

    let tabs = path(root, &["contents", "tabbedSearchResultsRenderer", "tabs"])
        .and_then(|v| v.as_array());
    let selected_section_list = sec_cont
        .or_else(|| {
            tabs.and_then(|arr| {
                arr.iter()
                    .find(|tab| {
                        tab.get("tabRenderer")
                            .and_then(|r| r.get("selected"))
                            .and_then(|s| s.as_bool())
                            == Some(true)
                    })
                    .or_else(|| arr.first())
            })
            .and_then(|tab| path(tab, &["tabRenderer", "content", "sectionListRenderer"]))
        })
        .or_else(|| path(root, &["contents", "sectionListRenderer"]));

    let Some(section_list) = selected_section_list else {
        return SearchPage {
            sections: Vec::new(),
            items: Vec::new(),
            continuation: None,
        };
    };

    let mut sections = Vec::new();
    let mut flat_items = Vec::new();
    let mut loose_items = Vec::new();
    let mut seen_keys = std::collections::HashSet::<String>::new();
    let mut continuation = extract_continuation(section_list);

    let mut push_unique = |item: MediaItem, target: &mut Vec<MediaItem>| {
        let key = media_item_dedup_key(&item);
        if seen_keys.insert(key) {
            flat_items.push(item.clone());
            target.push(item);
        }
    };

    if let Some(contents) = section_list.get("contents").and_then(|v| v.as_array()) {
        for entry in contents {
            if let Some(card) = entry.get("musicCardShelfRenderer") {
                if let Some(sec) = parse_card_shelf(card) {
                    let mut deduped = Vec::new();
                    for item in sec.items {
                        push_unique(item, &mut deduped);
                    }
                    if !deduped.is_empty() {
                        sections.push(BrowseSection { items: deduped, ..sec });
                    }
                }
            }
            if let Some(shelf) = entry.get("musicShelfRenderer") {
                if continuation.is_none() {
                    continuation = extract_continuation(shelf);
                }
                let title = shelf
                    .get("title")
                    .and_then(runs_text)
                    .filter(|s| !s.is_empty())
                    .unwrap_or_else(|| "Results".to_string());
                let raw_items: Vec<MediaItem> = shelf
                    .get("contents")
                    .and_then(|v| v.as_array())
                    .map(|arr| arr.iter().filter_map(parse_content_item).collect())
                    .unwrap_or_default();
                let mut deduped = Vec::new();
                for item in raw_items {
                    push_unique(item, &mut deduped);
                }
                if !deduped.is_empty() {
                    sections.push(BrowseSection {
                        title,
                        strapline: None,
                        items: deduped,
                        browse_id: None,
                        params: None,
                    });
                }
            }
            if let Some(item_sec) = entry.get("itemSectionRenderer") {
                if continuation.is_none() {
                    continuation = extract_continuation(item_sec);
                }
                if let Some(sub_arr) = item_sec.get("contents").and_then(|v| v.as_array()) {
                    for sub in sub_arr {
                        if let Some(card) = sub.get("musicCardShelfRenderer") {
                            if let Some(sec) = parse_card_shelf(card) {
                                let mut deduped = Vec::new();
                                for item in sec.items {
                                    push_unique(item, &mut deduped);
                                }
                                if !deduped.is_empty() {
                                    sections.push(BrowseSection { items: deduped, ..sec });
                                }
                            }
                        } else if let Some(shelf) = sub.get("musicShelfRenderer") {
                            if continuation.is_none() {
                                continuation = extract_continuation(shelf);
                            }
                            let title = shelf
                                .get("title")
                                .and_then(runs_text)
                                .filter(|s| !s.is_empty())
                                .unwrap_or_else(|| "Results".to_string());
                            let raw_items: Vec<MediaItem> = shelf
                                .get("contents")
                                .and_then(|v| v.as_array())
                                .map(|arr| arr.iter().filter_map(parse_content_item).collect())
                                .unwrap_or_default();
                            let mut deduped = Vec::new();
                            for item in raw_items {
                                push_unique(item, &mut deduped);
                            }
                            if !deduped.is_empty() {
                                sections.push(BrowseSection {
                                    title,
                                    strapline: None,
                                    items: deduped,
                                    browse_id: None,
                                    params: None,
                                });
                            }
                        } else if let Some(item) = parse_content_item(sub) {
                            push_unique(item, &mut loose_items);
                        }
                    }
                }
            }
        }
    }

    if !loose_items.is_empty() {
        sections.push(BrowseSection {
            title: "Results".to_string(),
            strapline: None,
            items: loose_items,
            browse_id: None,
            params: None,
        });
    }

    SearchPage {
        sections,
        items: flat_items,
        continuation,
    }
}

fn media_item_dedup_key(item: &MediaItem) -> String {
    match item {
        MediaItem::Song { track } => format!("song:{}", track.id),
        MediaItem::Album { browse_id, .. } => format!("album:{browse_id}"),
        MediaItem::Playlist { browse_id, .. } => format!("playlist:{browse_id}"),
        MediaItem::Artist { browse_id, .. } => format!("artist:{browse_id}"),
    }
}

pub fn parse_search_suggestions(root: &Value) -> Vec<String> {
    let Some(contents) = root.get("contents").and_then(|v| v.as_array()) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for section in contents {
        let Some(runs) = path(section, &["searchSuggestionsSectionRenderer", "contents"])
            .and_then(|v| v.as_array())
        else {
            continue;
        };
        for item in runs {
            let text = path(item, &["searchSuggestionRenderer", "suggestion"])
                .and_then(runs_text)
                .or_else(|| {
                    path(
                        item,
                        &[
                            "searchSuggestionRenderer",
                            "navigationEndpoint",
                            "searchEndpoint",
                            "query",
                        ],
                    )
                    .and_then(|v| v.as_str())
                    .map(ToOwned::to_owned)
                });
            if let Some(t) = text.filter(|s| !s.trim().is_empty()) {
                if !out.contains(&t) {
                    out.push(t);
                }
            }
        }
    }
    out
}

pub fn parse_playlist_or_album(browse_id: &str, root: &Value) -> PlaylistDetail {
    let two_col = path(root, &["contents", "twoColumnBrowseResultsRenderer"]);
    let header_obj = two_col
        .and_then(|tc| tc.get("tabs"))
        .and_then(|v| v.as_array())
        .and_then(|tabs| tabs.first())
        .and_then(|t| path(t, &["tabRenderer", "content", "sectionListRenderer", "contents"]))
        .and_then(|v| v.as_array())
        .and_then(|arr| arr.first())
        .and_then(|item| {
            item.get("musicResponsiveHeaderRenderer").or_else(|| {
                path(
                    item,
                    &[
                        "musicEditablePlaylistDetailHeaderRenderer",
                        "header",
                        "musicResponsiveHeaderRenderer",
                    ],
                )
            })
        })
        .or_else(|| path(root, &["header", "musicDetailHeaderRenderer"]))
        .or_else(|| path(root, &["header", "musicResponsiveHeaderRenderer"]))
        .or_else(|| {
            path(
                root,
                &[
                    "header",
                    "musicEditablePlaylistDetailHeaderRenderer",
                    "header",
                    "musicResponsiveHeaderRenderer",
                ],
            )
        });

    let title = header_obj
        .and_then(|h| h.get("title"))
        .and_then(runs_text)
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "Playlist".to_string());
    let subtitle = header_obj.and_then(|h| h.get("subtitle")).and_then(runs_text);
    let description = header_obj
        .and_then(|h| {
            path(h, &["description", "musicDescriptionShelfRenderer", "description"])
                .or_else(|| h.get("description"))
        })
        .and_then(runs_text);
    let thumbnail_url = header_obj
        .and_then(|h| h.get("thumbnail"))
        .and_then(best_thumbnail_url);

    let mut header_artists = Vec::new();
    if let Some(runs) = header_obj
        .and_then(|h| path(h, &["straplineTextOne", "runs"]))
        .and_then(|v| v.as_array())
    {
        for run in runs {
            let txt = run
                .get("text")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .unwrap_or("");
            if txt.is_empty() || matches!(txt, "•" | "·" | "," | "&" | "и") {
                continue;
            }
            let bid = path(run, &["navigationEndpoint", "browseEndpoint", "browseId"])
                .and_then(|v| v.as_str())
                .map(ToOwned::to_owned);
            header_artists.push(ArtistRef {
                id: bid,
                name: txt.to_string(),
            });
        }
    }
    if header_artists.is_empty() {
        if let Some(ref sub) = subtitle {
            header_artists = parse_artists_from_subtitle(sub);
        }
    }

    let secondary_sections = two_col
        .and_then(|tc| path(tc, &["secondaryContents", "sectionListRenderer", "contents"]))
        .and_then(|v| v.as_array());
    let single_col_sections = path(
        root,
        &["contents", "singleColumnBrowseResultsRenderer", "tabs"],
    )
    .and_then(|v| v.as_array())
    .and_then(|tabs| tabs.first())
    .and_then(|t| path(t, &["tabRenderer", "content", "sectionListRenderer", "contents"]))
    .and_then(|v| v.as_array());
    let cont_shelf = path(root, &["continuationContents", "musicPlaylistShelfContinuation"])
        .or_else(|| path(root, &["continuationContents", "musicShelfContinuation"]));

    let received_items = root
        .get("onResponseReceivedActions")
        .and_then(|v| v.as_array())
        .and_then(|arr| {
            arr.iter().find_map(|act| {
                path(act, &["appendContinuationItemsAction", "continuationItems"])
                    .or_else(|| path(act, &["reloadContinuationItemsCommand", "continuationItems"]))
                    .and_then(|v| v.as_array())
            })
        });

    let shelf_obj = cont_shelf
        .or_else(|| find_first_shelf(secondary_sections))
        .or_else(|| find_first_shelf(single_col_sections));

    let is_album = browse_id.starts_with("MPREb_");
    let raw_items = shelf_obj
        .and_then(|s| s.get("contents"))
        .and_then(|v| v.as_array())
        .or(received_items);

    let mut tracks: Vec<Track> = raw_items
        .map(|arr| {
            arr.iter()
                .filter_map(|e| match parse_content_item(e)? {
                    MediaItem::Song { track } => Some(track),
                    _ => None,
                })
                .collect()
        })
        .unwrap_or_default();

    for tr in &mut tracks {
        if tr.artists.is_empty() && !header_artists.is_empty() {
            tr.artists = header_artists.clone();
        }
        if tr.thumbnail_url.is_none() {
            tr.thumbnail_url = thumbnail_url.clone();
        }
        if tr.album.is_none() && is_album {
            tr.album = Some(AlbumRef {
                id: Some(browse_id.to_string()),
                name: title.clone(),
            });
        }
    }

    let playlist_id = shelf_obj
        .and_then(|s| s.get("playlistId"))
        .and_then(|v| v.as_str())
        .map(ToOwned::to_owned)
        .or_else(|| {
            header_obj
                .and_then(|h| h.get("buttons"))
                .and_then(|v| v.as_array())
                .and_then(|btns| {
                    btns.iter().find_map(|b| {
                        path(
                            b,
                            &[
                                "musicPlayButtonRenderer",
                                "playNavigationEndpoint",
                                "watchEndpoint",
                                "playlistId",
                            ],
                        )
                        .and_then(|v| v.as_str())
                        .map(ToOwned::to_owned)
                    })
                })
        })
        .unwrap_or_else(|| browse_id.trim_start_matches("VL").to_string());

    let continuation = shelf_obj
        .and_then(extract_continuation)
        .or_else(|| received_items.and_then(|v| extract_continuation_from_items(v)))
        .or_else(|| {
            secondary_sections
                .and_then(|secs| secs.last())
                .and_then(extract_continuation)
        });

    PlaylistDetail {
        browse_id: browse_id.to_string(),
        playlist_id,
        title,
        subtitle,
        description,
        thumbnail_url,
        artists: header_artists,
        tracks,
        continuation,
    }
}

pub fn parse_artist(browse_id: &str, root: &Value) -> ArtistDetail {
    let header = path(root, &["header", "musicImmersiveHeaderRenderer"])
        .or_else(|| path(root, &["header", "musicVisualHeaderRenderer"]));
    let name = header
        .and_then(|h| h.get("title"))
        .and_then(runs_text)
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "Artist".to_string());
    let description = header
        .and_then(|h| h.get("description"))
        .and_then(runs_text);
    let subscriber_text = header
        .and_then(|h| {
            path(
                h,
                &[
                    "subscriptionButton",
                    "subscribeButtonRenderer",
                    "subscriberCountText",
                ],
            )
        })
        .and_then(runs_text);
    let thumbnail_url = header
        .and_then(|h| h.get("thumbnail"))
        .and_then(best_thumbnail_url);

    let sections = path(
        root,
        &["contents", "singleColumnBrowseResultsRenderer", "tabs"],
    )
    .and_then(|v| v.as_array())
    .and_then(|tabs| tabs.first())
    .and_then(|t| path(t, &["tabRenderer", "content", "sectionListRenderer", "contents"]))
    .and_then(|v| v.as_array())
    .map(|arr| arr.iter().filter_map(parse_section_entry).collect())
    .unwrap_or_default();

    ArtistDetail {
        browse_id: browse_id.to_string(),
        name,
        description,
        subscriber_text,
        thumbnail_url,
        sections,
    }
}

pub fn parse_next_queue_and_lyrics(root: &Value) -> NextQueueResult {
    let tabs = path(
        root,
        &[
            "contents",
            "singleColumnMusicWatchNextResultsRenderer",
            "tabbedRenderer",
            "watchNextTabbedResultsRenderer",
            "tabs",
        ],
    )
    .and_then(|v| v.as_array());

    let lyrics_browse_id = tabs
        .and_then(|arr| {
            arr.iter().skip(1).find_map(|tab| {
                let id = path(tab, &["tabRenderer", "endpoint", "browseEndpoint", "browseId"])
                    .and_then(|v| v.as_str())?;
                id.starts_with("MPLYt").then(|| id.to_string())
            })
        })
        .or_else(|| {
            tabs.and_then(|arr| {
                arr.iter().skip(1).find_map(|tab| {
                    let renderer = tab.get("tabRenderer")?;
                    let title = renderer.get("title").and_then(|v| v.as_str())?;
                    if title.eq_ignore_ascii_case("Lyrics") || title.eq_ignore_ascii_case("Текст")
                    {
                        path(renderer, &["endpoint", "browseEndpoint", "browseId"])
                            .and_then(|v| v.as_str())
                            .map(ToOwned::to_owned)
                    } else {
                        None
                    }
                })
            })
        });

    let queue_renderer = tabs
        .and_then(|arr| arr.first())
        .and_then(|t| path(t, &["tabRenderer", "content", "musicQueueRenderer"]));

    let panel = queue_renderer
        .and_then(|q| path(q, &["content", "playlistPanelRenderer"]))
        .or_else(|| path(root, &["continuationContents", "playlistPanelContinuation"]));

    let title = queue_renderer
        .and_then(|q| path(q, &["header", "musicQueueHeaderRenderer", "subtitle"]))
        .and_then(runs_text)
        .or_else(|| {
            panel.and_then(|p| {
                p.get("title")
                    .and_then(|v| v.as_str().map(ToOwned::to_owned).or_else(|| runs_text(v)))
                    .or_else(|| p.get("titleText").and_then(runs_text))
            })
        })
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());

    let tracks = panel
        .and_then(|p| p.get("contents"))
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|entry| {
                    let vr = entry.get("playlistPanelVideoRenderer").or_else(|| {
                        path(
                            entry,
                            &[
                                "playlistPanelVideoWrapperRenderer",
                                "primaryRenderer",
                                "playlistPanelVideoRenderer",
                            ],
                        )
                    })?;
                    parse_playlist_panel_track(vr)
                })
                .collect()
        })
        .unwrap_or_default();

    NextQueueResult {
        tracks,
        lyrics_browse_id,
        continuation: panel.and_then(extract_continuation),
        title,
    }
}

pub fn extract_counterpart_video_id(target_video_id: &str, root: &Value) -> Option<String> {
    let tabs = path(
        root,
        &[
            "contents",
            "singleColumnMusicWatchNextResultsRenderer",
            "tabbedRenderer",
            "watchNextTabbedResultsRenderer",
            "tabs",
        ],
    )
    .and_then(|v| v.as_array());

    let contents = tabs
        .and_then(|arr| arr.first())
        .and_then(|t| {
            path(
                t,
                &[
                    "tabRenderer",
                    "content",
                    "musicQueueRenderer",
                    "content",
                    "playlistPanelRenderer",
                    "contents",
                ],
            )
        })
        .and_then(|v| v.as_array())?;

    for entry in contents {
        let Some(wrapper) = entry.get("playlistPanelVideoWrapperRenderer") else {
            continue;
        };
        let primary_vid = path(
            wrapper,
            &["primaryRenderer", "playlistPanelVideoRenderer", "videoId"],
        )
        .and_then(|v| v.as_str());
        if primary_vid != Some(target_video_id) {
            continue;
        }
        if let Some(counterparts) = wrapper.get("counterpart").and_then(|v| v.as_array()) {
            for cp in counterparts {
                if let Some(cp_vid) = path(
                    cp,
                    &["counterpartRenderer", "playlistPanelVideoRenderer", "videoId"],
                )
                .and_then(|v| v.as_str())
                {
                    if !cp_vid.is_empty() && cp_vid != target_video_id {
                        return Some(cp_vid.to_string());
                    }
                }
            }
        }
    }
    None
}

pub fn parse_lyrics_browse(track_id: &str, root: &Value) -> Option<LyricsData> {
    let section_contents = path(root, &["contents", "sectionListRenderer", "contents"])
        .and_then(|v| v.as_array())?;

    for entry in section_contents {
        if let Some(timed) = entry.get("musicTimedLyricsRenderer") {
            let lines: Vec<LyricsLine> = timed
                .get("timedLyricsData")
                .and_then(|v| v.as_array())
                .map(|arr| {
                    arr.iter()
                        .filter_map(|line_el| {
                            let text = line_el
                                .get("lyricLine")
                                .and_then(|v| v.as_str())
                                .map(str::trim)
                                .unwrap_or("");
                            if text.is_empty() {
                                return None;
                            }
                            let cue = line_el.get("cueRange")?;
                            let start_ms = parse_json_i64(cue.get("startTimeMilliseconds")?)?;
                            let end_ms = cue
                                .get("endTimeMilliseconds")
                                .and_then(parse_json_i64);
                            Some(LyricsLine {
                                start_time_ms: start_ms,
                                end_time_ms: end_ms,
                                text: text.to_string(),
                            })
                        })
                        .collect()
                })
                .unwrap_or_default();

            if !lines.is_empty() {
                let plain = lines
                    .iter()
                    .map(|l| l.text.as_str())
                    .collect::<Vec<_>>()
                    .join("\n");
                return Some(LyricsData {
                    track_id: track_id.to_string(),
                    lines,
                    plain_text: Some(plain),
                    source: LyricsSource::YtmTimed,
                    attribution: timed.get("sourceMessage").and_then(runs_text),
                    is_instrumental: false,
                    provider: Some(LyricsProvider::Ytm),
                });
            }
        }

        if let Some(desc) = entry.get("musicDescriptionShelfRenderer") {
            if let Some(text) = desc
                .get("description")
                .and_then(runs_text)
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
            {
                return Some(LyricsData {
                    track_id: track_id.to_string(),
                    lines: Vec::new(),
                    plain_text: Some(text),
                    source: LyricsSource::YtmPlain,
                    attribution: desc.get("footer").and_then(runs_text),
                    is_instrumental: false,
                    provider: Some(LyricsProvider::Ytm),
                });
            }
        }
    }
    None
}

pub fn parse_account_menu(root: &Value) -> Option<AccountProfileInfo> {
    let header = root.get("actions").and_then(|v| v.as_array()).and_then(|arr| {
        arr.iter().find_map(|action| {
            path(
                action,
                &[
                    "openPopupAction",
                    "popup",
                    "multiPageMenuRenderer",
                    "header",
                    "activeAccountHeaderRenderer",
                ],
            )
        })
    })?;

    Some(AccountProfileInfo {
        name: header.get("accountName").and_then(runs_text),
        handle: header
            .get("channelHandle")
            .and_then(runs_text)
            .or_else(|| header.get("email").and_then(runs_text)),
        avatar_url: header
            .get("accountPhoto")
            .and_then(best_thumbnail_url),
    })
}

pub fn parse_player_payload(
    video_id: &str,
    client_name: &str,
    root: &Value,
) -> ParsedPlayerResult {
    let playability = root.get("playabilityStatus");
    let status = playability
        .and_then(|p| p.get("status"))
        .and_then(|v| v.as_str())
        .unwrap_or("ERROR")
        .to_string();
    let reason = playability
        .and_then(|p| p.get("reason"))
        .and_then(|v| v.as_str())
        .map(ToOwned::to_owned)
        .or_else(|| {
            playability
                .and_then(|p| path(p, &["errorScreen", "playerErrorMessageRenderer", "reason"]))
                .and_then(runs_text)
        });

    let streaming_data = root.get("streamingData");
    let expires_in = streaming_data
        .and_then(|sd| sd.get("expiresInSeconds"))
        .and_then(parse_json_i64)
        .unwrap_or(21_540);

    let codecs_re = codecs_regex();
    let audio_formats = streaming_data
        .and_then(|sd| sd.get("adaptiveFormats"))
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|fmt| {
                    let mime = fmt.get("mimeType").and_then(|v| v.as_str())?;
                    if !mime.starts_with("audio/") {
                        return None;
                    }
                    let itag = fmt.get("itag").and_then(parse_json_i64)? as i32;
                    let bitrate = fmt
                        .get("bitrate")
                        .or_else(|| fmt.get("averageBitrate"))
                        .and_then(parse_json_i64)
                        .unwrap_or(0)
                        .max(0) as u64;
                    let codec = codecs_re
                        .captures(mime)
                        .and_then(|c| c.get(1))
                        .map(|m| m.as_str().to_string())
                        .unwrap_or_else(|| {
                            if mime.contains("opus") {
                                "opus".to_string()
                            } else {
                                "aac".to_string()
                            }
                        });
                    let approx_duration_ms = fmt
                        .get("approxDurationMs")
                        .and_then(parse_json_i64)
                        .filter(|&v| v > 0)
                        .map(|v| v as u64);
                    Some(ParsedAdaptiveAudio {
                        itag,
                        mime_type: mime.to_string(),
                        bitrate_bps: bitrate,
                        approx_duration_ms,
                        direct_url: fmt
                            .get("url")
                            .and_then(|v| v.as_str())
                            .map(ToOwned::to_owned),
                        signature_cipher: fmt
                            .get("signatureCipher")
                            .or_else(|| fmt.get("cipher"))
                            .and_then(|v| v.as_str())
                            .map(ToOwned::to_owned),
                        codec,
                    })
                })
                .collect()
        })
        .unwrap_or_default();

    let mut video_formats: Vec<ParsedProgressiveVideo> = streaming_data
        .and_then(|sd| sd.get("adaptiveFormats"))
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|fmt| {
                    let mime = fmt.get("mimeType").and_then(|v| v.as_str())?;
                    if !mime.starts_with("video/") {
                        return None;
                    }
                    let itag = fmt.get("itag").and_then(parse_json_i64)? as i32;
                    let width = fmt.get("width").and_then(parse_json_i64).unwrap_or(0).max(0) as u32;
                    let height = fmt.get("height").and_then(parse_json_i64).unwrap_or(0).max(0) as u32;
                    let quality_label = fmt
                        .get("qualityLabel")
                        .and_then(|v| v.as_str())
                        .map(ToOwned::to_owned)
                        .unwrap_or_else(|| format!("{height}p"));
                    Some(ParsedProgressiveVideo {
                        itag,
                        mime_type: mime.to_string(),
                        quality_label,
                        width,
                        height,
                        direct_url: fmt
                            .get("url")
                            .and_then(|v| v.as_str())
                            .map(ToOwned::to_owned),
                        signature_cipher: fmt
                            .get("signatureCipher")
                            .or_else(|| fmt.get("cipher"))
                            .and_then(|v| v.as_str())
                            .map(ToOwned::to_owned),
                    })
                })
                .collect()
        })
        .unwrap_or_default();

    if let Some(prog) = streaming_data.and_then(|sd| sd.get("formats")).and_then(|v| v.as_array()) {
        for fmt in prog {
            let Some(mime) = fmt.get("mimeType").and_then(|v| v.as_str()) else {
                continue;
            };
            if !mime.starts_with("video/") {
                continue;
            }
            let Some(itag) = fmt.get("itag").and_then(parse_json_i64) else {
                continue;
            };
            let width = fmt.get("width").and_then(parse_json_i64).unwrap_or(0).max(0) as u32;
            let height = fmt.get("height").and_then(parse_json_i64).unwrap_or(0).max(0) as u32;
            let quality_label = fmt
                .get("qualityLabel")
                .and_then(|v| v.as_str())
                .map(ToOwned::to_owned)
                .unwrap_or_else(|| format!("{height}p"));
            video_formats.push(ParsedProgressiveVideo {
                itag: itag as i32,
                mime_type: mime.to_string(),
                quality_label,
                width,
                height,
                direct_url: fmt.get("url").and_then(|v| v.as_str()).map(ToOwned::to_owned),
                signature_cipher: fmt
                    .get("signatureCipher")
                    .or_else(|| fmt.get("cipher"))
                    .and_then(|v| v.as_str())
                    .map(ToOwned::to_owned),
            });
        }
    }

    let loudness_db = path(root, &["playerConfig", "audioConfig", "loudnessDb"])
        .and_then(|v| v.as_f64().or_else(|| v.as_str().and_then(|s| s.parse().ok())));
    let duration_ms = path(root, &["videoDetails", "lengthSeconds"])
        .and_then(parse_json_i64)
        .filter(|&v| v > 0)
        .map(|s| (s as u64) * 1000);
    let music_video_type = path(root, &["videoDetails", "musicVideoType"])
        .and_then(|v| v.as_str())
        .map(ToOwned::to_owned);

    ParsedPlayerResult {
        video_id: video_id.to_string(),
        client_name: client_name.to_string(),
        playability_status: status,
        playability_reason: reason,
        audio_formats,
        video_formats,
        duration_ms,
        expires_in_seconds: expires_in,
        loudness_db,
        music_video_type,
    }
}

fn parse_section_entry(entry: &Value) -> Option<BrowseSection> {
    if let Some(carousel) = entry.get("musicCarouselShelfRenderer") {
        let header = path(carousel, &["header", "musicCarouselShelfBasicHeaderRenderer"]);
        let title = header
            .and_then(|h| h.get("title"))
            .and_then(runs_text)
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "Recommended".to_string());
        let strapline = header.and_then(|h| h.get("strapline")).and_then(runs_text);
        let browse_ep = header.and_then(|h| {
            path(
                h,
                &[
                    "moreContentButton",
                    "buttonRenderer",
                    "navigationEndpoint",
                    "browseEndpoint",
                ],
            )
        });
        let items: Vec<MediaItem> = carousel
            .get("contents")
            .and_then(|v| v.as_array())
            .map(|arr| arr.iter().filter_map(parse_content_item).collect())
            .unwrap_or_default();
        if items.is_empty() {
            return None;
        }
        return Some(BrowseSection {
            title,
            strapline,
            items,
            browse_id: browse_ep
                .and_then(|ep| ep.get("browseId"))
                .and_then(|v| v.as_str())
                .map(ToOwned::to_owned),
            params: browse_ep
                .and_then(|ep| ep.get("params"))
                .and_then(|v| v.as_str())
                .map(ToOwned::to_owned),
        });
    }

    if let Some(shelf) = entry.get("musicShelfRenderer") {
        let title = shelf
            .get("title")
            .and_then(runs_text)
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "Tracks".to_string());
        let items: Vec<MediaItem> = shelf
            .get("contents")
            .and_then(|v| v.as_array())
            .map(|arr| arr.iter().filter_map(parse_content_item).collect())
            .unwrap_or_default();
        if items.is_empty() {
            return None;
        }
        return Some(BrowseSection {
            title,
            strapline: None,
            items,
            browse_id: None,
            params: None,
        });
    }

    if let Some(grid) = entry.get("gridRenderer") {
        let title = path(grid, &["header", "gridHeaderRenderer", "title"])
            .and_then(runs_text)
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "Collection".to_string());
        let items: Vec<MediaItem> = grid
            .get("items")
            .and_then(|v| v.as_array())
            .map(|arr| arr.iter().filter_map(parse_content_item).collect())
            .unwrap_or_default();
        if items.is_empty() {
            return None;
        }
        return Some(BrowseSection {
            title,
            strapline: None,
            items,
            browse_id: None,
            params: None,
        });
    }

    None
}

fn parse_card_shelf(card: &Value) -> Option<BrowseSection> {
    let header_title = path(card, &["header", "musicCardShelfHeaderBasicRenderer", "title"])
        .and_then(runs_text)
        .unwrap_or_else(|| "Top Result".to_string());
    let main_title = card.get("title").and_then(runs_text)?;
    let main_subtitle = card
        .get("subtitle")
        .and_then(runs_text)
        .unwrap_or_default();
    let thumb = card.get("thumbnail").and_then(best_thumbnail_url);
    let on_tap = card.get("onTap");
    let video_id = on_tap
        .and_then(|o| path(o, &["watchEndpoint", "videoId"]))
        .and_then(|v| v.as_str());
    let browse_id = on_tap
        .and_then(|o| path(o, &["browseEndpoint", "browseId"]))
        .and_then(|v| v.as_str());

    let main_item = if let Some(vid) = video_id.filter(|s| !s.is_empty()) {
        Some(MediaItem::Song {
            track: Track {
                id: vid.to_string(),
                title: main_title,
                artists: parse_artists_from_subtitle(&main_subtitle),
                album: None,
                duration_seconds: None,
                thumbnail_url: thumb,
                is_explicit: false,
                like_status: crate::models::LikeStatus::None,
                playlist_id: None,
                set_video_id: None,
            },
        })
    } else if let Some(bid) = browse_id.filter(|s| !s.is_empty()) {
        Some(classify_browse_item(bid, main_title, main_subtitle, thumb, None))
    } else {
        None
    };

    let mut combined = Vec::new();
    if let Some(m) = main_item {
        combined.push(m);
    }
    if let Some(sub) = card.get("contents").and_then(|v| v.as_array()) {
        combined.extend(sub.iter().filter_map(parse_content_item));
    }

    if combined.is_empty() {
        None
    } else {
        Some(BrowseSection {
            title: header_title,
            strapline: None,
            items: combined,
            browse_id: None,
            params: None,
        })
    }
}

fn parse_content_item(wrapper: &Value) -> Option<MediaItem> {
    if let Some(resp) = wrapper.get("musicResponsiveListItemRenderer") {
        return parse_responsive_item(resp);
    }
    if let Some(two_row) = wrapper.get("musicTwoRowItemRenderer") {
        return parse_two_row_item(two_row);
    }
    None
}

fn parse_responsive_item(item: &Value) -> Option<MediaItem> {
    let flex_columns = item.get("flexColumns").and_then(|v| v.as_array())?;
    let title_col = flex_columns
        .first()
        .and_then(|c| path(c, &["musicResponsiveListItemFlexColumnRenderer", "text"]));
    let title = title_col
        .and_then(runs_text)
        .filter(|s| !s.trim().is_empty())?;
    let thumb = item.get("thumbnail").and_then(best_thumbnail_url);

    let video_id = path(item, &["playlistItemData", "videoId"])
        .and_then(|v| v.as_str())
        .or_else(|| {
            path(
                item,
                &[
                    "overlay",
                    "musicItemThumbnailOverlayRenderer",
                    "content",
                    "musicPlayButtonRenderer",
                    "playNavigationEndpoint",
                    "watchEndpoint",
                    "videoId",
                ],
            )
            .and_then(|v| v.as_str())
        })
        .or_else(|| {
            title_col
                .and_then(|tc| tc.get("runs"))
                .and_then(|v| v.as_array())
                .and_then(|runs| {
                    runs.iter().find_map(|r| {
                        path(r, &["navigationEndpoint", "watchEndpoint", "videoId"])
                            .and_then(|v| v.as_str())
                    })
                })
        });

    let secondary_runs: Vec<&Value> = flex_columns
        .iter()
        .skip(1)
        .flat_map(|col| {
            path(col, &["musicResponsiveListItemFlexColumnRenderer", "text", "runs"])
                .and_then(|v| v.as_array())
                .into_iter()
                .flatten()
        })
        .collect();

    if let Some(vid) = video_id.filter(|s| !s.is_empty()) {
        let mut artists = Vec::new();
        let mut album = None;
        let mut duration_sec = None;
        let dur_re = duration_regex();

        for run in &secondary_runs {
            let text = run
                .get("text")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .unwrap_or("");
            if text.is_empty() || matches!(text, "•" | "·" | ",") {
                continue;
            }
            let browse = path(run, &["navigationEndpoint", "browseEndpoint"]);
            let browse_id = browse
                .and_then(|b| b.get("browseId"))
                .and_then(|v| v.as_str());
            let page_type = browse
                .and_then(|b| {
                    path(
                        b,
                        &[
                            "browseEndpointContextSupportedConfigs",
                            "browseEndpointContextMusicConfig",
                            "pageType",
                        ],
                    )
                })
                .and_then(|v| v.as_str());

            if page_type == Some("MUSIC_PAGE_TYPE_ALBUM")
                || browse_id.is_some_and(|id| id.starts_with("MPREb_"))
            {
                album = Some(AlbumRef {
                    id: browse_id.map(ToOwned::to_owned),
                    name: text.to_string(),
                });
            } else if page_type == Some("MUSIC_PAGE_TYPE_ARTIST")
                || browse_id.is_some_and(|id| id.starts_with("UC"))
            {
                artists.push(ArtistRef {
                    id: browse_id.map(ToOwned::to_owned),
                    name: text.to_string(),
                });
            } else if dur_re.is_match(text) {
                duration_sec = parse_duration_seconds(text);
            }
        }

        if duration_sec.is_none() {
            if let Some(fixed_cols) = item.get("fixedColumns").and_then(|v| v.as_array()) {
                for col in fixed_cols {
                    if let Some(text) =
                        path(col, &["musicResponsiveListItemFixedColumnRenderer", "text"])
                            .and_then(runs_text)
                    {
                        if dur_re.is_match(text.trim()) {
                            duration_sec = parse_duration_seconds(text.trim());
                            break;
                        }
                    }
                }
            }
        }

        if artists.is_empty() {
            if let Some(sub_text) = flex_columns
                .get(1)
                .and_then(|c| path(c, &["musicResponsiveListItemFlexColumnRenderer", "text"]))
                .and_then(runs_text)
            {
                artists = parse_artists_from_subtitle(&sub_text);
            }
        }

        let is_explicit = item
            .get("badges")
            .and_then(|v| v.as_array())
            .is_some_and(|badges| {
                badges.iter().any(|b| {
                    path(b, &["musicInlineBadgeRenderer", "icon", "iconType"])
                        .and_then(|v| v.as_str())
                        == Some("MUSIC_EXPLICIT_BADGE")
                })
            });

        let playlist_id = path(
            item,
            &[
                "overlay",
                "musicItemThumbnailOverlayRenderer",
                "content",
                "musicPlayButtonRenderer",
                "playNavigationEndpoint",
                "watchEndpoint",
                "playlistId",
            ],
        )
        .and_then(|v| v.as_str())
        .map(ToOwned::to_owned);

        return Some(MediaItem::Song {
            track: Track {
                id: vid.to_string(),
                title,
                artists,
                album,
                duration_seconds: duration_sec,
                thumbnail_url: thumb,
                is_explicit,
                like_status: crate::models::LikeStatus::None,
                playlist_id,
                set_video_id: path(item, &["playlistItemData", "playlistSetVideoId"])
                    .and_then(|v| v.as_str())
                    .map(ToOwned::to_owned),
            },
        });
    }

    let browse_ep = path(item, &["navigationEndpoint", "browseEndpoint"]).or_else(|| {
        title_col
            .and_then(|tc| tc.get("runs"))
            .and_then(|v| v.as_array())
            .and_then(|runs| {
                runs.iter()
                    .find_map(|r| path(r, &["navigationEndpoint", "browseEndpoint"]))
            })
    })?;
    let browse_id = browse_ep.get("browseId").and_then(|v| v.as_str())?;
    let subtitle = flex_columns
        .get(1)
        .and_then(|c| path(c, &["musicResponsiveListItemFlexColumnRenderer", "text"]))
        .and_then(runs_text)
        .unwrap_or_default();

    Some(classify_browse_item(browse_id, title, subtitle, thumb, None))
}

fn parse_two_row_item(item: &Value) -> Option<MediaItem> {
    let title = item
        .get("title")
        .and_then(runs_text)
        .filter(|s| !s.trim().is_empty())?;
    let subtitle = item.get("subtitle").and_then(runs_text).unwrap_or_default();
    let thumb = item.get("thumbnailRenderer").and_then(best_thumbnail_url);
    let nav = item.get("navigationEndpoint");

    if let Some(vid) = nav
        .and_then(|n| path(n, &["watchEndpoint", "videoId"]))
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
    {
        let mut artists = Vec::new();
        let mut album = None;
        if let Some(runs) = path(item, &["subtitle", "runs"]).and_then(|v| v.as_array()) {
            for run in runs {
                let text = run
                    .get("text")
                    .and_then(|v| v.as_str())
                    .map(str::trim)
                    .unwrap_or("");
                if text.is_empty() || matches!(text, "•" | "·" | ",") {
                    continue;
                }
                let browse = path(run, &["navigationEndpoint", "browseEndpoint"]);
                let browse_id = browse
                    .and_then(|b| b.get("browseId"))
                    .and_then(|v| v.as_str());
                let page_type = browse
                    .and_then(|b| {
                        path(
                            b,
                            &[
                                "browseEndpointContextSupportedConfigs",
                                "browseEndpointContextMusicConfig",
                                "pageType",
                            ],
                        )
                    })
                    .and_then(|v| v.as_str());
                if page_type == Some("MUSIC_PAGE_TYPE_ALBUM")
                    || browse_id.is_some_and(|id| id.starts_with("MPREb_"))
                {
                    album = Some(AlbumRef {
                        id: browse_id.map(ToOwned::to_owned),
                        name: text.to_string(),
                    });
                } else if page_type == Some("MUSIC_PAGE_TYPE_ARTIST")
                    || browse_id.is_some_and(|id| id.starts_with("UC"))
                {
                    artists.push(ArtistRef {
                        id: browse_id.map(ToOwned::to_owned),
                        name: text.to_string(),
                    });
                }
            }
        }
        if artists.is_empty() {
            artists = parse_artists_from_subtitle(&subtitle);
        }
        return Some(MediaItem::Song {
            track: Track {
                id: vid.to_string(),
                title,
                artists,
                album,
                duration_seconds: None,
                thumbnail_url: thumb,
                is_explicit: false,
                like_status: crate::models::LikeStatus::None,
                playlist_id: nav
                    .and_then(|n| path(n, &["watchEndpoint", "playlistId"]))
                    .and_then(|v| v.as_str())
                    .map(ToOwned::to_owned),
                set_video_id: None,
            },
        });
    }

    let browse_id = nav
        .and_then(|n| path(n, &["browseEndpoint", "browseId"]))
        .and_then(|v| v.as_str())?;
    let overlay_playlist_id = item
        .get("thumbnailOverlay")
        .and_then(|v| v.as_array())
        .and_then(|arr| arr.first())
        .and_then(|o| {
            path(
                o,
                &[
                    "musicItemThumbnailOverlayRenderer",
                    "content",
                    "musicPlayButtonRenderer",
                    "playNavigationEndpoint",
                    "watchPlaylistEndpoint",
                    "playlistId",
                ],
            )
        })
        .and_then(|v| v.as_str())
        .map(ToOwned::to_owned);

    Some(classify_browse_item(
        browse_id,
        title,
        subtitle,
        thumb,
        overlay_playlist_id,
    ))
}

fn parse_playlist_panel_track(vr: &Value) -> Option<Track> {
    let video_id = vr.get("videoId").and_then(|v| v.as_str())?;
    let title = vr
        .get("title")
        .and_then(runs_text)
        .filter(|s| !s.trim().is_empty())?;
    let mut artists = Vec::new();
    let mut album = None;

    if let Some(runs) = path(vr, &["longBylineText", "runs"]).and_then(|v| v.as_array()) {
        for run in runs {
            let text = run
                .get("text")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .unwrap_or("");
            if text.is_empty() || matches!(text, "•" | "·") {
                continue;
            }
            let bid = path(run, &["navigationEndpoint", "browseEndpoint", "browseId"])
                .and_then(|v| v.as_str());
            if let Some(id) = bid {
                if id.starts_with("UC") {
                    artists.push(ArtistRef {
                        id: Some(id.to_string()),
                        name: text.to_string(),
                    });
                } else if id.starts_with("MPREb_") {
                    album = Some(AlbumRef {
                        id: Some(id.to_string()),
                        name: text.to_string(),
                    });
                }
            }
        }
    }

    if artists.is_empty() {
        if let Some(short_text) = vr.get("shortBylineText").and_then(runs_text) {
            if !short_text.trim().is_empty() {
                artists.push(ArtistRef {
                    id: None,
                    name: short_text,
                });
            }
        }
    }

    let duration_seconds = vr
        .get("lengthText")
        .and_then(runs_text)
        .as_deref()
        .and_then(parse_duration_seconds);

    Some(Track {
        id: video_id.to_string(),
        title,
        artists,
        album,
        duration_seconds,
        thumbnail_url: vr.get("thumbnail").and_then(best_thumbnail_url),
        is_explicit: false,
        like_status: crate::models::LikeStatus::None,
        playlist_id: path(vr, &["navigationEndpoint", "watchEndpoint", "playlistId"])
            .and_then(|v| v.as_str())
            .map(ToOwned::to_owned),
        set_video_id: vr
            .get("playlistSetVideoId")
            .and_then(|v| v.as_str())
            .map(ToOwned::to_owned),
    })
}

fn classify_browse_item(
    browse_id: &str,
    title: String,
    subtitle: String,
    thumbnail_url: Option<String>,
    overlay_playlist_id: Option<String>,
) -> MediaItem {
    if browse_id.starts_with("MPREb_") {
        MediaItem::Album {
            browse_id: browse_id.to_string(),
            title,
            subtitle,
            thumbnail_url,
            year: None,
            playlist_id: overlay_playlist_id,
        }
    } else if browse_id.starts_with("UC") {
        MediaItem::Artist {
            browse_id: browse_id.to_string(),
            title,
            subtitle,
            thumbnail_url,
        }
    } else {
        MediaItem::Playlist {
            browse_id: browse_id.to_string(),
            playlist_id: overlay_playlist_id
                .unwrap_or_else(|| browse_id.trim_start_matches("VL").to_string()),
            title,
            subtitle,
            thumbnail_url,
        }
    }
}

fn find_first_shelf(arr: Option<&Vec<Value>>) -> Option<&Value> {
    arr?.iter().find_map(|el| {
        el.get("musicPlaylistShelfRenderer")
            .or_else(|| el.get("musicShelfRenderer"))
    })
}

fn extract_continuation_from_items(items: &[Value]) -> Option<String> {
    let last = items.last()?.get("continuationItemRenderer")?;
    path(
        last,
        &["continuationEndpoint", "continuationCommand", "token"],
    )
    .or_else(|| {
        path(
            last,
            &["continuationEndpoint", "browseContinuationData", "continuation"],
        )
    })
    .and_then(|v| v.as_str())
    .map(ToOwned::to_owned)
}

fn extract_continuation(container: &Value) -> Option<String> {
    if let Some(first) = container
        .get("continuations")
        .and_then(|v| v.as_array())
        .and_then(|arr| arr.first())
    {
        if let Some(tok) = path(first, &["nextContinuationData", "continuation"])
            .or_else(|| path(first, &["reloadContinuationData", "continuation"]))
            .and_then(|v| v.as_str())
        {
            return Some(tok.to_string());
        }
    }
    if let Some(items) = container.get("contents").and_then(|v| v.as_array()) {
        if let Some(tok) = extract_continuation_from_items(items) {
            return Some(tok);
        }
    }
    None
}

fn parse_artists_from_subtitle(subtitle: &str) -> Vec<ArtistRef> {
    let dur_re = duration_regex();
    let first = subtitle
        .split(['•', '·'])
        .map(str::trim)
        .filter(|s| !s.is_empty() && !dur_re.is_match(s))
        .find(|s| {
            let low = s.to_lowercase();
            !matches!(
                low.as_str(),
                "song"
                    | "video"
                    | "album"
                    | "ep"
                    | "single"
                    | "artist"
                    | "playlist"
                    | "podcast"
                    | "episode"
                    | "трек"
                    | "композиция"
                    | "песня"
                    | "видео"
                    | "клип"
                    | "музыкальное видео"
                    | "альбом"
                    | "сингл"
                    | "исполнитель"
                    | "плейлист"
                    | "подкаст"
                    | "выпуск"
            )
        });
    let Some(first) = first else {
        return Vec::new();
    };
    first
        .split([',', '&'])
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|name| ArtistRef {
            id: None,
            name: name.to_string(),
        })
        .collect()
}

fn path<'a>(root: &'a Value, keys: &[&str]) -> Option<&'a Value> {
    let mut cur = root;
    for key in keys {
        cur = cur.get(*key)?;
    }
    Some(cur)
}

fn runs_text(val: &Value) -> Option<String> {
    if let Some(arr) = val.get("runs").and_then(|v| v.as_array()) {
        let joined: String = arr
            .iter()
            .filter_map(|r| r.get("text").and_then(|t| t.as_str()))
            .collect();
        if !joined.trim().is_empty() {
            return Some(joined);
        }
    }
    val.get("simpleText")
        .and_then(|v| v.as_str())
        .map(ToOwned::to_owned)
}

fn best_thumbnail_url(val: &Value) -> Option<String> {
    let list = val
        .get("thumbnails")
        .or_else(|| path(val, &["musicThumbnailRenderer", "thumbnail", "thumbnails"]))
        .or_else(|| path(val, &["thumbnail", "thumbnails"]))
        .and_then(|v| v.as_array())?;

    let best = list.iter().max_by_key(|t| {
        let w = t.get("width").and_then(|v| v.as_u64()).unwrap_or(0);
        let h = t.get("height").and_then(|v| v.as_u64()).unwrap_or(0);
        w * h
    })?;
    let raw = best.get("url").and_then(|v| v.as_str())?;
    Some(upgrade_thumbnail_resolution(raw))
}

pub fn upgrade_thumbnail_resolution(url: &str) -> String {
    let normalized = if url.starts_with("//") {
        format!("https:{url}")
    } else {
        url.to_string()
    };

    if normalized.contains("googleusercontent.com") || normalized.contains("ggpht.com") {
        static WH_RE: OnceLock<Regex> = OnceLock::new();
        static S_RE: OnceLock<Regex> = OnceLock::new();
        let wh_re = WH_RE.get_or_init(|| Regex::new(r"=w\d+-h\d+[^?]*").expect("valid thumb regex"));
        if wh_re.is_match(&normalized) {
            return wh_re.replace(&normalized, "=w1000-h1000-l95-rj").into_owned();
        }
        let s_re = S_RE.get_or_init(|| Regex::new(r"=s\d+").expect("valid s thumb regex"));
        if s_re.is_match(&normalized) {
            return s_re.replace(&normalized, "=s1000").into_owned();
        }
        return normalized;
    }

    if normalized.contains("ytimg.com") || normalized.contains("img.youtube.com") {
        return normalized
            .replace("/default.jpg", "/hqdefault.jpg")
            .replace("/mqdefault.jpg", "/hqdefault.jpg")
            .replace("/default.webp", "/hqdefault.webp")
            .replace("/mqdefault.webp", "/hqdefault.webp");
    }

    normalized
}

fn parse_duration_seconds(text: &str) -> Option<u64> {
    let parts: Vec<u64> = text
        .trim()
        .split(':')
        .filter_map(|p| p.parse::<u64>().ok())
        .collect();
    match parts.as_slice() {
        [m, s] => Some(m * 60 + s),
        [h, m, s] => Some(h * 3600 + m * 60 + s),
        _ => None,
    }
}

fn parse_json_i64(val: &Value) -> Option<i64> {
    val.as_i64()
        .or_else(|| val.as_str().and_then(|s| s.parse::<i64>().ok()))
}

fn duration_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"^\d{1,2}:\d{2}(:\d{2})?$").expect("valid duration regex"))
}

fn codecs_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r#"codecs="([^"]+)""#).expect("valid codecs regex"))
}
