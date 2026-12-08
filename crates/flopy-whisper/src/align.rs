use std::collections::HashSet;

use flopy_core::models::LyricsLine;

#[derive(Debug, Clone)]
struct AsrSpan {
    start_ms: i64,
    end_ms: i64,
    norm: String,
    words: Vec<String>,
    bigrams: HashSet<(char, char)>,
}

fn is_section_header(line: &str) -> bool {
    let t = line.trim();
    if t.is_empty() {
        return true;
    }
    if (t.starts_with('[') && t.ends_with(']')) || (t.starts_with('(') && t.ends_with(')')) {
        let inner = t[1..t.len().saturating_sub(1)].to_lowercase();
        return inner.contains("verse")
            || inner.contains("chorus")
            || inner.contains("bridge")
            || inner.contains("intro")
            || inner.contains("outro")
            || inner.contains("pre-chorus")
            || inner.contains("hook")
            || inner.contains("instrumental")
            || inner.contains("куплет")
            || inner.contains("припев")
            || inner.contains("интро")
            || inner.contains("аутро")
            || inner.contains("бридж");
    }
    false
}

fn normalize_text(raw: &str) -> String {
    raw.chars()
        .map(|c| {
            if c.is_alphanumeric() {
                c.to_lowercase().next().unwrap_or(c)
            } else {
                ' '
            }
        })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn char_bigrams(norm: &str) -> HashSet<(char, char)> {
    let chars: Vec<char> = norm.chars().filter(|c| !c.is_whitespace()).collect();
    if chars.len() < 2 {
        return chars.into_iter().map(|c| (c, '\0')).collect();
    }
    chars.windows(2).map(|w| (w[0], w[1])).collect()
}

fn build_span(start_ms: i64, end_ms: i64, raw: &str) -> Option<AsrSpan> {
    let norm = normalize_text(raw);
    if norm.is_empty() {
        return None;
    }
    let words = norm.split_whitespace().map(ToString::to_string).collect();
    let bigrams = char_bigrams(&norm);
    Some(AsrSpan {
        start_ms,
        end_ms: end_ms.max(start_ms + 300),
        norm,
        words,
        bigrams,
    })
}

fn expand_asr_spans(asr_lines: &[LyricsLine]) -> Vec<AsrSpan> {
    let mut spans = Vec::new();
    for line in asr_lines {
        let start = line.start_time_ms.max(0);
        let end = line.end_time_ms.unwrap_or(start + 2500).max(start + 400);
        let words: Vec<&str> = line.text.split_whitespace().collect();
        if words.len() >= 10 && (end - start) >= 4500 {
            let mid = words.len() / 2;
            let first_half = words[..mid].join(" ");
            let second_half = words[mid..].join(" ");
            let total_chars = (first_half.chars().count() + second_half.chars().count()).max(1);
            let split_ms = start + ((end - start) * (first_half.chars().count() as i64)) / (total_chars as i64);
            if let Some(s1) = build_span(start, split_ms, &first_half) {
                spans.push(s1);
            }
            if let Some(s2) = build_span(split_ms, end, &second_half) {
                spans.push(s2);
            }
        } else if let Some(s) = build_span(start, end, &line.text) {
            spans.push(s);
        }
    }
    spans
}

fn span_similarity(plain: &AsrSpan, asr_norm: &str, asr_words: &[String], asr_bigrams: &HashSet<(char, char)>) -> f32 {
    if plain.bigrams.is_empty() || asr_bigrams.is_empty() {
        return 0.0;
    }
    if plain.norm == asr_norm {
        return 1.0;
    }

    let bg_overlap = plain.bigrams.intersection(asr_bigrams).count() as f32;
    let bg_dice = (2.0 * bg_overlap) / ((plain.bigrams.len() + asr_bigrams.len()) as f32);

    let token_dice = if plain.words.len() >= 2 && asr_words.len() >= 2 {
        let p_set: HashSet<&str> = plain.words.iter().map(String::as_str).collect();
        let a_set: HashSet<&str> = asr_words.iter().map(String::as_str).collect();
        let tok_overlap = p_set.intersection(&a_set).count() as f32;
        (2.0 * tok_overlap) / ((p_set.len() + a_set.len()) as f32)
    } else {
        bg_dice
    };

    (0.65 * bg_dice + 0.35 * token_dice).clamp(0.0, 1.0)
}

/// Aligns human-written unsynced lyrics lines against timed ASR segments using
/// monotonic dynamic programming and interpolates any unmatched lines cleanly.
pub fn align_plain_lyrics_to_asr_segments(
    plain_text: &str,
    asr_lines: &[LyricsLine],
    track_duration_ms: i64,
) -> Vec<LyricsLine> {
    let raw_lines: Vec<String> = plain_text
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !is_section_header(l))
        .map(ToString::to_string)
        .collect();

    if raw_lines.is_empty() {
        return Vec::new();
    }

    let spans = expand_asr_spans(asr_lines);
    let max_end_from_asr = spans.last().map(|s| s.end_ms).unwrap_or(0);
    let total_dur_ms = track_duration_ms.max(max_end_from_asr).max((raw_lines.len() as i64) * 2000);

    if spans.is_empty() {
        return distribute_proportionally(&raw_lines, 0, total_dur_ms);
    }

    let plain_spans: Vec<Option<AsrSpan>> = raw_lines
        .iter()
        .map(|l| build_span(0, 1000, l))
        .collect();

    let m = raw_lines.len();
    let n = spans.len();

    // DP table: best alignment score up to plain[i], asr[j].
    // Backpointer encodes: 0 = skip plain[i-1], 1 = skip asr[j-1], 2 = match (1 span), 3 = match (2 spans).
    let mut dp = vec![vec![0.0_f32; n + 1]; m + 1];
    let mut choice = vec![vec![0u8; n + 1]; m + 1];

    const MIN_MATCH_SIM: f32 = 0.24;

    for i in 1..=m {
        for j in 1..=n {
            // Option 0: leave plain[i-1] unanchored.
            let mut best = dp[i - 1][j];
            let mut act = 0u8;

            // Option 1: advance over asr[j-1].
            if dp[i][j - 1] > best {
                best = dp[i][j - 1];
                act = 1;
            }

            if let Some(ref p) = plain_spans[i - 1] {
                // Option 2: match plain[i-1] with asr[j-1].
                let s1 = span_similarity(p, &spans[j - 1].norm, &spans[j - 1].words, &spans[j - 1].bigrams);
                if s1 >= MIN_MATCH_SIM {
                    let cand = dp[i - 1][j - 1] + s1;
                    if cand > best {
                        best = cand;
                        act = 2;
                    }
                }

                // Option 3: match plain[i-1] with two contiguous spans asr[j-2..j].
                if j >= 2 {
                    let combined_norm = format!("{} {}", spans[j - 2].norm, spans[j - 1].norm);
                    let combined_words: Vec<String> = combined_norm.split_whitespace().map(ToString::to_string).collect();
                    let combined_bg = char_bigrams(&combined_norm);
                    let s2 = span_similarity(p, &combined_norm, &combined_words, &combined_bg);
                    if s2 >= MIN_MATCH_SIM + 0.04 {
                        let cand = dp[i - 1][j - 2] + s2 + 0.02;
                        if cand > best {
                            best = cand;
                            act = 3;
                        }
                    }
                }
            }

            dp[i][j] = best;
            choice[i][j] = act;
        }
    }

    let mut anchors: Vec<Option<(i64, i64)>> = vec![None; m];
    let mut i = m;
    let mut j = n;
    while i > 0 && j > 0 {
        match choice[i][j] {
            0 => i -= 1,
            1 => j -= 1,
            2 => {
                anchors[i - 1] = Some((spans[j - 1].start_ms, spans[j - 1].end_ms));
                i -= 1;
                j -= 1;
            }
            3 => {
                anchors[i - 1] = Some((spans[j - 2].start_ms, spans[j - 1].end_ms));
                i -= 1;
                j -= 2;
            }
            _ => break,
        }
    }

    let anchored_count = anchors.iter().filter(|a| a.is_some()).count();
    if anchored_count == 0 {
        let start_bound = spans.first().map(|s| s.start_ms).unwrap_or(0);
        let end_bound = spans.last().map(|s| s.end_ms).unwrap_or(total_dur_ms).max(start_bound + 1000);
        return distribute_proportionally(&raw_lines, start_bound, end_bound);
    }

    // Fill unanchored lines by weighted interpolation between surrounding anchors.
    let mut out = Vec::with_capacity(m);
    let mut resolved: Vec<(i64, i64)> = vec![(0, 0); m];
    let mut idx = 0usize;
    while idx < m {
        if let Some((s, e)) = anchors[idx] {
            resolved[idx] = (s, e);
            idx += 1;
            continue;
        }
        let gap_start = idx;
        while idx < m && anchors[idx].is_none() {
            idx += 1;
        }
        let gap_end = idx; // exclusive

        let left_end = if gap_start > 0 {
            resolved[gap_start - 1].1
        } else {
            0
        };
        let right_start = if gap_end < m {
            anchors[gap_end].map(|(s, _)| s).unwrap_or(total_dur_ms)
        } else {
            total_dur_ms
        };

        let seg_slice = &raw_lines[gap_start..gap_end];
        let seg_start = left_end.max(0);
        let seg_end = right_start.max(seg_start + ((seg_slice.len() as i64) * 500));
        let interp = distribute_proportionally(seg_slice, seg_start, seg_end);
        for (offset, line) in interp.into_iter().enumerate() {
            resolved[gap_start + offset] = (
                line.start_time_ms,
                line.end_time_ms.unwrap_or(line.start_time_ms + 500),
            );
        }
    }

    // Enforce strict monotonic timestamps across all lines.
    let mut prev_start = -1i64;
    for (k, text) in raw_lines.into_iter().enumerate() {
        let (mut s, mut e) = resolved[k];
        if s <= prev_start {
            s = prev_start + 250;
        }
        if e <= s + 300 {
            e = s + 400;
        }
        if k + 1 < m && resolved[k + 1].0 > s + 300 {
            e = e.min(resolved[k + 1].0);
        }
        prev_start = s;
        out.push(LyricsLine {
            start_time_ms: s,
            end_time_ms: Some(e.max(s + 350)),
            text,
        });
    }

    out
}

fn distribute_proportionally(lines: &[String], start_ms: i64, end_ms: i64) -> Vec<LyricsLine> {
    if lines.is_empty() {
        return Vec::new();
    }
    let span = (end_ms - start_ms).max((lines.len() as i64) * 500);
    let weights: Vec<usize> = lines
        .iter()
        .map(|l| l.chars().count().clamp(4, 120))
        .collect();
    let total_w: usize = weights.iter().sum::<usize>().max(1);

    let mut cur = start_ms;
    let mut out = Vec::with_capacity(lines.len());
    for (idx, (text, w)) in lines.iter().zip(weights).enumerate() {
        let dur = if idx + 1 == lines.len() {
            (start_ms + span - cur).max(400)
        } else {
            ((span * (w as i64)) / (total_w as i64)).max(400)
        };
        let next = cur + dur;
        out.push(LyricsLine {
            start_time_ms: cur,
            end_time_ms: Some(next),
            text: text.clone(),
        });
        cur = next;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aligns_russian_plain_lyrics_with_asr_typos_and_interpolates_gaps() {
        let plain = "[Куплет 1]\nУтопила телефон пока мы расслаблялись\nПропустила твой звонок\nПозабыты свидания в супермаркете\nЗадерживали у охраны";
        let asr = vec![
            LyricsLine {
                start_time_ms: 12_000,
                end_time_ms: Some(15_800),
                text: "Утопила телефон пока мы расслабали".to_string(),
            },
            LyricsLine {
                start_time_ms: 16_000,
                end_time_ms: Some(18_200),
                text: "пропустила твой звонок".to_string(),
            },
            LyricsLine {
                start_time_ms: 23_000,
                end_time_ms: Some(26_500),
                text: "задерживали у охрана".to_string(),
            },
        ];

        let synced = align_plain_lyrics_to_asr_segments(plain, &asr, 40_000);
        assert_eq!(synced.len(), 4);
        assert_eq!(synced[0].text, "Утопила телефон пока мы расслаблялись");
        assert_eq!(synced[0].start_time_ms, 12_000);
        assert_eq!(synced[1].start_time_ms, 16_000);
        assert!(synced[2].start_time_ms >= 18_200 && synced[2].start_time_ms < 23_000);
        assert_eq!(synced[3].start_time_ms, 23_000);
    }

    #[test]
    fn aligns_japanese_cjk_lyrics_without_spaces() {
        let plain = "あなたの心だけで\n気がつけば君の前でおはよう\n知らない間に眠って現れた";
        let asr = vec![
            LyricsLine {
                start_time_ms: 8_000,
                end_time_ms: Some(11_000),
                text: "あなたの心だけで".to_string(),
            },
            LyricsLine {
                start_time_ms: 21_500,
                end_time_ms: Some(25_000),
                text: "気がつけば飲みたの前でおはよう".to_string(),
            },
            LyricsLine {
                start_time_ms: 25_500,
                end_time_ms: Some(29_000),
                text: "知らななんだに眠って現れた".to_string(),
            },
        ];

        let synced = align_plain_lyrics_to_asr_segments(plain, &asr, 35_000);
        assert_eq!(synced.len(), 3);
        assert_eq!(synced[0].start_time_ms, 8_000);
        assert_eq!(synced[1].start_time_ms, 21_500);
        assert_eq!(synced[2].start_time_ms, 25_500);
    }
}
