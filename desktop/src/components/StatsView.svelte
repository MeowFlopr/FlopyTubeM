<script lang="ts">
  import Icon from './Icon.svelte';
  import TrackRow from './TrackRow.svelte';
  import { formatArtists, formatListenDuration } from '../lib/ipc';
  import type {
    AppLanguage,
    ListeningStats,
    LocalPlaylistSummary,
    Track,
  } from '../lib/types';
  import type { Translations } from '../lib/i18n';

  let {
    stats,
    accountHistory,
    loading,
    lang,
    t,
    activeTrackId,
    isPlaying,
    downloadedIdSet,
    downloadingIds,
    localPlaylists,
    withEffectiveLike,
    onPlayTrack,
    onPlayNext,
    onAddToQueue,
    onToggleLike,
    onDownload,
    onDeleteDownload,
    onAddToPlaylist,
    onOpenArtist,
  }: {
    stats: ListeningStats | null;
    accountHistory: Track[];
    loading: boolean;
    lang: AppLanguage;
    t: Translations;
    activeTrackId: string | null;
    isPlaying: boolean;
    downloadedIdSet: Set<string>;
    downloadingIds: Set<string>;
    localPlaylists: LocalPlaylistSummary[];
    withEffectiveLike: (tr: Track) => Track;
    onPlayTrack: (tr: Track, queue: Track[]) => void;
    onPlayNext: (tr: Track) => void;
    onAddToQueue: (tr: Track) => void;
    onToggleLike: (tr: Track) => void;
    onDownload: (tr: Track) => void;
    onDeleteDownload: (tr: Track) => void;
    onAddToPlaylist: (plId: string, tr: Track) => void;
    onOpenArtist: (id: string | null, name?: string, trackId?: string, trackTitle?: string) => void;
  } = $props();
</script>

<div class="stats-wrap">
  <div class="hero-header surface-tonal">
    <div class="stats-hero-icon"><Icon name="stats" size={34} /></div>
    <div class="hero-info">
      <h1>{t.stats.title}</h1>
      <p class="hero-sub">{t.stats.sourceNote}</p>
    </div>
  </div>

  {#if loading}
    <div class="state-center"><span class="spinner"></span></div>
  {:else if stats}
    <div class="kpi-grid">
      <div class="kpi-card surface-tonal">
        <span class="kpi-lbl">{t.stats.today}</span>
        <span class="kpi-val">{formatListenDuration(stats.todayMs, lang)}</span>
      </div>
      <div class="kpi-card surface-tonal">
        <span class="kpi-lbl">{t.stats.week}</span>
        <span class="kpi-val">{formatListenDuration(stats.weekMs, lang)}</span>
      </div>
      <div class="kpi-card surface-tonal">
        <span class="kpi-lbl">{t.stats.month}</span>
        <span class="kpi-val">{formatListenDuration(stats.monthMs, lang)}</span>
      </div>
      <div class="kpi-card surface-tonal">
        <span class="kpi-lbl">{t.stats.allTime}</span>
        <span class="kpi-val">{formatListenDuration(stats.allTimeMs, lang)}</span>
      </div>
    </div>

    {#if stats.favoriteTrack}
      {@const fav = stats.favoriteTrack}
      <div
        class="fav-banner surface-tonal state-layer"
        role="button"
        tabindex="0"
        onclick={() => onPlayTrack(fav.track, [fav.track])}
        onkeydown={(e) => e.key === 'Enter' && onPlayTrack(fav.track, [fav.track])}
      >
        {#if fav.track.thumbnailUrl}
          <img class="fav-art" src={fav.track.thumbnailUrl} alt={fav.track.title} />
        {:else}
          <div class="fav-art empty"><Icon name="musicNote" size={28} /></div>
        {/if}
        <div class="fav-meta">
          <span class="fav-tag">
            <Icon name="heartFilled" size={13} />
            <span>{t.stats.favoriteTrack}</span>
          </span>
          <div class="fav-title line-clamp-1">{fav.track.title}</div>
          <div class="fav-sub line-clamp-1">
            {formatArtists(fav.track)} · {formatListenDuration(fav.totalListenedMs, lang)} · {fav.playCount} {t.stats.playsUnit}
          </div>
        </div>
        <span class="fav-play-pill">
          <Icon name="play" size={20} />
        </span>
      </div>
    {/if}

    {#if stats.topArtists.length > 0}
      <section class="sec-block">
        <h3>{t.stats.topArtists}</h3>
        <div class="artist-chips">
          {#each stats.topArtists as art}
            <div class="artist-stat surface-tonal">
              <div class="as-name line-clamp-1">{art.name}</div>
              <div class="as-sub">
                {formatListenDuration(art.totalListenedMs, lang)} · {art.playCount} {t.stats.playsUnit}
              </div>
            </div>
          {/each}
        </div>
      </section>
    {/if}

    {#if stats.topTracks.length > 0}
      <section class="sec-block">
        <h3>{t.stats.topTracks}</h3>
        <div class="track-list">
          {#each stats.topTracks as item, idx (`${item.track.id}-${idx}`)}
            <div class="stat-track-wrap">
              <TrackRow
                track={withEffectiveLike(item.track)}
                index={idx}
                isActive={activeTrackId === item.track.id}
                {isPlaying}
                isDownloaded={downloadedIdSet.has(item.track.id)}
                isDownloading={downloadingIds.has(item.track.id)}
                {t}
                {localPlaylists}
                onPlay={() =>
                  onPlayTrack(
                    item.track,
                    stats.topTracks.map((x) => x.track),
                  )}
                onPlayNext={() => onPlayNext(item.track)}
                onAddToQueue={() => onAddToQueue(item.track)}
                onToggleLike={() => onToggleLike(item.track)}
                onDownload={() => onDownload(item.track)}
                onDeleteDownload={() => onDeleteDownload(item.track)}
                onAddToPlaylist={(plId) => onAddToPlaylist(plId, item.track)}
                {onOpenArtist}
              />
              <span class="stat-pill">
                {formatListenDuration(item.totalListenedMs, lang)}
              </span>
            </div>
          {/each}
        </div>
      </section>
    {:else}
      <div class="empty-msg">{t.stats.empty}</div>
    {/if}

    {#if accountHistory.length > 0}
      <section class="sec-block">
        <h3>{t.stats.accountHistory}</h3>
        <div class="track-list">
          {#each accountHistory.slice(0, 20) as tr, idx (`acct-${tr.id}-${idx}`)}
            <TrackRow
              track={withEffectiveLike(tr)}
              index={idx}
              isActive={activeTrackId === tr.id}
              {isPlaying}
              isDownloaded={downloadedIdSet.has(tr.id)}
              isDownloading={downloadingIds.has(tr.id)}
              {t}
              {localPlaylists}
              onPlay={() => onPlayTrack(tr, accountHistory)}
              onPlayNext={() => onPlayNext(tr)}
              onAddToQueue={() => onAddToQueue(tr)}
              onToggleLike={() => onToggleLike(tr)}
              onDownload={() => onDownload(tr)}
              onDeleteDownload={() => onDeleteDownload(tr)}
              onAddToPlaylist={(plId) => onAddToPlaylist(plId, tr)}
              {onOpenArtist}
            />
          {/each}
        </div>
      </section>
    {/if}
  {/if}
</div>

<style>
  .stats-wrap {
    display: flex;
    flex-direction: column;
    gap: 20px;
  }

  .hero-header {
    display: flex;
    align-items: center;
    gap: 20px;
    padding: 22px;
    border-radius: 28px;
  }

  .stats-hero-icon {
    width: 72px;
    height: 72px;
    border-radius: 22px;
    background: var(--md-primary-container);
    color: var(--md-on-primary-container);
    display: flex;
    align-items: center;
    justify-content: center;
    flex-shrink: 0;
  }

  .hero-info h1 {
    margin: 0 0 6px 0;
    font-size: 26px;
    font-weight: 800;
    letter-spacing: -0.02em;
  }

  .hero-sub {
    margin: 0;
    font-size: 13px;
    color: var(--md-on-surface-variant);
  }

  .kpi-grid {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(170px, 1fr));
    gap: 12px;
  }

  .kpi-card {
    padding: 18px 20px;
    border-radius: 22px;
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .kpi-lbl {
    font-size: 12px;
    font-weight: 600;
    color: var(--md-on-surface-variant);
  }

  .kpi-val {
    font-size: 24px;
    font-weight: 800;
    letter-spacing: -0.02em;
    color: var(--md-on-surface);
  }

  .fav-banner {
    padding: 16px 18px;
    border-radius: 24px;
    display: flex;
    align-items: center;
    gap: 16px;
    cursor: pointer;
    overflow: hidden;
  }

  .fav-banner:hover {
    transform: translateY(-2px);
  }

  .fav-art {
    width: 72px;
    height: 72px;
    border-radius: 16px;
    object-fit: cover;
    flex-shrink: 0;
  }

  .fav-art.empty {
    background: var(--md-surface-highest);
    display: flex;
    align-items: center;
    justify-content: center;
    color: var(--md-on-surface-variant);
  }

  .fav-meta {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  .fav-tag {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    font-size: 11px;
    font-weight: 700;
    text-transform: uppercase;
    letter-spacing: 0.05em;
    color: var(--md-primary);
  }

  .fav-title {
    font-size: 18px;
    font-weight: 700;
  }

  .fav-sub {
    font-size: 13px;
    color: var(--md-on-surface-variant);
  }

  .fav-play-pill {
    width: 44px;
    height: 44px;
    border-radius: 999px;
    background: var(--md-primary);
    color: var(--md-on-primary);
    display: flex;
    align-items: center;
    justify-content: center;
    flex-shrink: 0;
  }

  .sec-block {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  .sec-block h3 {
    margin: 0;
    font-size: 18px;
    font-weight: 700;
  }

  .artist-chips {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(190px, 1fr));
    gap: 10px;
  }

  .artist-stat {
    padding: 13px 15px;
    border-radius: 18px;
    display: flex;
    flex-direction: column;
    gap: 3px;
  }

  .as-name {
    font-size: 14px;
    font-weight: 700;
  }

  .as-sub {
    font-size: 12px;
    color: var(--md-on-surface-variant);
  }

  .track-list {
    display: flex;
    flex-direction: column;
    gap: 3px;
  }

  .stat-track-wrap {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .stat-track-wrap > :global(.track-row) {
    flex: 1;
    min-width: 0;
  }

  .stat-pill {
    font-size: 11.5px;
    font-weight: 600;
    color: var(--md-on-surface-variant);
    padding: 4px 10px;
    border-radius: 999px;
    background: color-mix(in srgb, var(--md-on-surface) 7%, transparent);
    white-space: nowrap;
  }

  .empty-msg {
    padding: 28px;
    text-align: center;
    color: var(--md-on-surface-variant);
    font-size: 14px;
  }

  .state-center {
    min-height: 200px;
    display: flex;
    align-items: center;
    justify-content: center;
  }
</style>
