use flopy_core::innertube::InnerTubeClient;
use flopy_core::models::{AudioQuality, MediaItem, ProxyConfig, SearchFilter};

#[tokio::main]
async fn main() {
    let client = InnerTubeClient::new(ProxyConfig::default(), "ru".into(), "RU".into())
        .expect("init client");

    println!("=== 1. Connectivity ===");
    match client.test_connectivity().await {
        Ok(s) => println!("OK: {s}"),
        Err(e) => println!("FAIL: {e}"),
    }

    println!("=== 2. Home ===");
    match client.get_home(None).await {
        Ok(home) => {
            println!("Sections: {}", home.sections.len());
            for sec in home.sections.iter().take(4) {
                println!("  - {} ({} items)", sec.title, sec.items.len());
            }
        }
        Err(e) => println!("Home FAIL: {e}"),
    }

    println!("=== 3. Search 'Daft Punk Instant Crush' ===");
    let mut first_song_id = None;
    match client
        .search("Daft Punk Instant Crush", SearchFilter::Songs, None)
        .await
    {
        Ok(page) => {
            println!("Sections: {}, Items: {}", page.sections.len(), page.items.len());
            for item in page.items.iter().take(3) {
                if let MediaItem::Song { track } = item {
                    println!("  Song: {} - {} ({})", track.id, track.title, track.artist_display());
                    if first_song_id.is_none() {
                        first_song_id = Some(track.id.clone());
                    }
                }
            }
        }
        Err(e) => println!("Search FAIL: {e}"),
    }

    if let Some(vid) = first_song_id {
        println!("=== 4. Resolve Audio Stream for {vid} ===");
        match client.resolve_audio_stream(&vid, AudioQuality::High, false).await {
            Ok(stream) => {
                println!(
                    "Resolved: client={}, itag={}, codec={}, bitrate={}, loudness={:?}",
                    stream.client_used,
                    stream.itag,
                    stream.codec,
                    stream.bitrate_bps,
                    stream.loudness_db
                );
                let http = client.http_client().await;
                let probe = http
                    .get(&stream.url)
                    .header("User-Agent", &stream.user_agent)
                    .header("Range", "bytes=0-16383")
                    .send()
                    .await;
                match probe {
                    Ok(resp) => {
                        let status = resp.status();
                        let cl = resp.headers().get("content-range").cloned();
                        let bytes = resp.bytes().await.unwrap_or_default();
                        println!("CDN Probe: HTTP {status}, range={cl:?}, bytes={}", bytes.len());
                    }
                    Err(e) => println!("CDN Probe FAIL: {e}"),
                }
            }
            Err(e) => println!("Resolve FAIL: {e}"),
        }
    }
}
