<script lang="ts">
  import Icon from './Icon.svelte';
  import M3ColorPicker from './M3ColorPicker.svelte';
  import M3Segmented from './M3Segmented.svelte';
  import M3Select from './M3Select.svelte';
  import M3Slider from './M3Slider.svelte';
  import M3Switch from './M3Switch.svelte';
  import { APP_ICON_ASSETS } from '../lib/icons';
  import { ipc } from '../lib/ipc';
  import type {
    AppIconStyle,
    AppLanguage,
    AudioQuality,
    CacheAudioMode,
    CloseBehavior,
    DownloadFormat,
    EqSettings,
    LyricsProvider,
    PairingInfo,
    PaletteSource,
    ProxyConfig,
    ProxyMode,
    SurfaceStyle,
    SyncPeer,
    ThemeMode,
    UserPreferences,
  } from '../lib/types';
  import type { Translations } from '../lib/i18n';

  let {
    prefs,
    outputDevices,
    cacheSizeBytes,
    defaultDownloadDir,
    t,
    onUpdatePrefs,
    onRefreshDevices,
    onCacheCleared,
  }: {
    prefs: UserPreferences;
    outputDevices: string[];
    cacheSizeBytes: number;
    defaultDownloadDir: string;
    t: Translations;
    onUpdatePrefs: (next: UserPreferences) => Promise<void>;
    onRefreshDevices: () => Promise<void>;
    onCacheCleared: () => void;
  } = $props();

  let proxyTestState = $state<{ loading: boolean; text: string | null; isErr: boolean }>({
    loading: false,
    text: null,
    isErr: false,
  });
  let cacheNotice = $state<string | null>(null);

  let syncSelf = $state<SyncPeer | null>(null);
  let syncPeers = $state<SyncPeer[]>([]);
  let syncManualAddr = $state('');
  let syncCodeInput = $state('');
  let pairingInfo = $state<PairingInfo | null>(null);
  let syncBusy = $state(false);
  let syncNotice = $state<{ text: string; isErr: boolean } | null>(null);

  async function refreshLanSync(refreshCode = false) {
    try {
      const [me, list, pairing] = await Promise.all([
        ipc.getLanSyncStatus(),
        ipc.getLanPeers(),
        ipc.getPairingInfo(refreshCode).catch(() => pairingInfo),
      ]);
      syncSelf = me;
      syncPeers = list;
      if (pairing) pairingInfo = pairing;
    } catch {
      // Ignore transient LAN poll error
    }
  }

  $effect(() => {
    void refreshLanSync(false);
    const timer = window.setInterval(() => void refreshLanSync(false), 3000);
    return () => clearInterval(timer);
  });

  async function handlePairByCode() {
    const clean = syncCodeInput.replace(/\s+/g, '');
    if (clean.length < 4) return;
    syncBusy = true;
    syncNotice = null;
    try {
      const res = await ipc.pairByCode(clean);
      syncCodeInput = '';
      syncNotice = {
        text: res.accountReceived
          ? t.syncAccountShared.replace('{name}', res.peer.deviceName)
          : t.syncPairedSuccess.replace('{name}', res.peer.deviceName),
        isErr: false,
      };
      await refreshLanSync(false);
    } catch (err) {
      syncNotice = { text: String(err), isErr: true };
    } finally {
      syncBusy = false;
    }
  }

  async function handleShareAccount(peerId: string) {
    syncBusy = true;
    syncNotice = null;
    try {
      const name = await ipc.shareAccountToPeer(peerId);
      syncNotice = { text: t.syncAccountShared.replace('{name}', name), isErr: false };
    } catch (err) {
      syncNotice = { text: String(err), isErr: true };
    } finally {
      syncBusy = false;
    }
  }

  async function handleProbeManualPeer() {
    const raw = syncManualAddr.trim();
    const [host, portStr] = raw.split(':');
    const port = Number(portStr);
    if (!host || !Number.isFinite(port) || port <= 0) {
      syncNotice = { text: t.syncManualPlaceholder, isErr: true };
      return;
    }
    syncBusy = true;
    syncNotice = null;
    try {
      await ipc.probeLanPeer(host, Math.trunc(port));
      syncManualAddr = '';
      await refreshLanSync();
    } catch (err) {
      syncNotice = { text: String(err), isErr: true };
    } finally {
      syncBusy = false;
    }
  }

  async function handleHandoffSend(peerId: string) {
    syncBusy = true;
    syncNotice = null;
    try {
      await ipc.sendPlaybackHandoff(peerId);
      syncNotice = { text: t.syncHandoffSent, isErr: false };
    } catch (err) {
      syncNotice = { text: String(err), isErr: true };
    } finally {
      syncBusy = false;
    }
  }

  async function handleHandoffPull(peerId: string) {
    syncBusy = true;
    syncNotice = null;
    try {
      const ok = await ipc.pullPlaybackHandoff(peerId);
      syncNotice = { text: ok ? t.syncHandoffPulled : t.syncHandoffEmpty, isErr: !ok };
    } catch (err) {
      syncNotice = { text: String(err), isErr: true };
    } finally {
      syncBusy = false;
    }
  }

  async function handleSyncBundle(peerId: string, push: boolean) {
    syncBusy = true;
    syncNotice = null;
    try {
      const summary = await ipc.syncDataWithPeer(peerId, push);
      syncNotice = {
        text: t.syncBundleDone
          .replace('{presets}', String(summary.presetsCount))
          .replace('{tracks}', String(summary.addedTracks)),
        isErr: false,
      };
    } catch (err) {
      syncNotice = { text: String(err), isErr: true };
    } finally {
      syncBusy = false;
    }
  }
  let draftProxy = $state<ProxyConfig>({
    mode: 'SYSTEM',
    host: '',
    port: 8080,
    username: '',
    password: '',
  });

  $effect(() => {
    draftProxy = {
      mode: prefs.proxy.mode,
      host: prefs.proxy.host,
      port: prefs.proxy.port,
      username: prefs.proxy.username ?? '',
      password: prefs.proxy.password ?? '',
    };
  });

  function patch(partial: Partial<UserPreferences>) {
    void onUpdatePrefs({ ...prefs, ...partial });
  }

  async function handleTestProxy() {
    proxyTestState = { loading: true, text: null, isErr: false };
    try {
      const res = await ipc.testProxyConnection(draftProxy);
      proxyTestState = { loading: false, text: res, isErr: false };
    } catch (err) {
      proxyTestState = { loading: false, text: String(err), isErr: true };
    }
  }

  async function handleApplyProxy() {
    proxyTestState = { loading: true, text: null, isErr: false };
    try {
      await onUpdatePrefs({ ...prefs, proxy: { ...draftProxy } });
      const res = await ipc.testProxyConnection(draftProxy);
      proxyTestState = { loading: false, text: res, isErr: false };
    } catch (err) {
      proxyTestState = { loading: false, text: String(err), isErr: true };
    }
  }

  async function handleClearCache() {
    const freed = await ipc.clearAppCache();
    cacheNotice = `${t.prefs.cacheCleared}: ${(freed / (1024 * 1024)).toFixed(1)} MB`;
    onCacheCleared();
  }

  async function handleClearLyricsCache() {
    await ipc.clearLyricsCacheOnly();
    cacheNotice = `${t.prefs.clearLyricsCache}: OK`;
  }

  async function handlePickDownloadFolder() {
    const picked = await ipc.pickDownloadFolder();
    if (picked) {
      patch({ downloadDir: picked });
    }
  }

  const presetColors = ['#7C5CFF', '#3B82F6', '#EC4899', '#10B981', '#F59E0B', '#EF4444'];
  const contentLangOptions = [
    { value: 'ru', label: 'Русский (ru)' },
    { value: 'en', label: 'English (en)' },
    { value: 'uk', label: 'Українська (uk)' },
    { value: 'ja', label: '日本語 (ja)' },
    { value: 'de', label: 'Deutsch (de)' },
  ];
  const contentCountryOptions = ['RU', 'US', 'GB', 'DE', 'JP', 'KR', 'KZ', 'UA', 'PL'].map(
    (code) => ({ value: code, label: code }),
  );
  const deviceOptions = $derived([
    { value: '', label: t.prefs.defaultDevice },
    ...outputDevices.map((d) => ({ value: d, label: d })),
  ]);

  const eqBandLabels = ['60Hz', '230Hz', '910Hz', '3.6kHz', '14kHz'];
  const eqPresets = [
    { id: 'FLAT', label: 'Flat', bands: [0, 0, 0, 0, 0], bass: 0 },
    { id: 'BASS', label: 'Bass+', bands: [5.5, 3.5, 0, -0.5, -1], bass: 0.45 },
    { id: 'VOCAL', label: 'Vocal', bands: [-1.5, 1, 3.5, 3, 1], bass: 0 },
    { id: 'ROCK', label: 'Rock', bands: [4, 1.5, -1, 2.5, 3.5], bass: 0.15 },
    { id: 'CLUB', label: 'Club', bands: [4.5, 2.5, 0, 2, 4], bass: 0.3 },
    { id: 'ACOUSTIC', label: 'Acoustic', bands: [2, 1, 1.5, 2.5, 2], bass: 0.1 },
  ];
  const speedOptions = [0.75, 1.0, 1.25, 1.5];
  const baseEq = $derived<EqSettings>(
    prefs.eq ?? { enabled: false, preset: 'FLAT', bandsDb: [0, 0, 0, 0, 0], bassBoost: 0, reverbAmount: 0, spatialWidth: 0, speed: 1.0 },
  );
  let eqDraft = $state<EqSettings | null>(null);
  const eqState = $derived(eqDraft ?? baseEq);

  $effect(() => {
    void prefs.eq;
    eqDraft = null;
  });

  const enabledOnlineSources: LyricsProvider[] = $derived(
    prefs.lyricsSources ?? (['YTM', 'LRCLIB', 'NETEASE', 'LYRICS_OVH'] as LyricsProvider[]),
  );

  function toggleOnlineSource(prov: LyricsProvider) {
    const exists = enabledOnlineSources.includes(prov);
    const next: LyricsProvider[] = exists
      ? enabledOnlineSources.filter((p) => p !== prov)
      : [...enabledOnlineSources, prov];
    patch({ lyricsSources: next });
  }

  function applyEqPreview(partial: Partial<EqSettings>) {
    const next = { ...eqState, ...partial };
    eqDraft = next;
    void ipc.applyEqLive(next);
  }

  function patchEq(partial: Partial<EqSettings>) {
    const next = { ...eqState, ...partial };
    eqDraft = next;
    patch({ eq: next });
  }

  function updateEqBandPreview(idx: number, val: number) {
    const next = [...(eqState.bandsDb ?? [0, 0, 0, 0, 0])];
    next[idx] = val;
    applyEqPreview({ enabled: true, preset: 'CUSTOM', bandsDb: next });
  }

  function updateEqBandCommit(idx: number, val: number) {
    const next = [...(eqState.bandsDb ?? [0, 0, 0, 0, 0])];
    next[idx] = val;
    patchEq({ enabled: true, preset: 'CUSTOM', bandsDb: next });
  }
</script>

<div class="settings-page scroll-y">
  <h1>{t.settings}</h1>

  <div class="settings-grid">
    <div class="settings-col">
      <section class="surface-tonal sec-card">
        <h2>{t.settingsSections.general}</h2>

        <div class="row-control inline">
          <span class="lbl">{t.prefs.interfaceLang}</span>
          <M3Segmented
            value={prefs.language}
            compact
            options={[
              { value: 'RU', label: 'Русский' },
              { value: 'EN', label: 'English' },
            ]}
            onChange={(v) => patch({ language: v as AppLanguage })}
          />
        </div>

        <div class="two-col-selects">
          <div class="row-control">
            <span class="lbl">{t.prefs.contentLang}</span>
            <M3Select
              value={prefs.contentLanguage}
              options={contentLangOptions}
              onChange={(v) => patch({ contentLanguage: v })}
            />
          </div>

          <div class="row-control">
            <span class="lbl">{t.prefs.contentCountry}</span>
            <M3Select
              value={prefs.contentCountry}
              options={contentCountryOptions}
              onChange={(v) => patch({ contentCountry: v })}
            />
          </div>
        </div>
      </section>

      <section class="surface-tonal sec-card">
        <h2>{t.settingsSections.audio}</h2>

        <div class="row-control">
          <span class="lbl">{t.prefs.audioQuality}</span>
          <M3Segmented
            value={prefs.audioQuality}
            options={[
              { value: 'AUTO', label: t.prefs.qualityAuto },
              { value: 'HIGH', label: t.prefs.qualityHigh },
              { value: 'MEDIUM', label: t.prefs.qualityMedium },
              { value: 'LOW', label: t.prefs.qualityLow },
            ]}
            onChange={(v) => patch({ audioQuality: v as AudioQuality })}
          />
        </div>

        <div class="row-control">
          <span class="lbl">{t.prefs.outputDevice}</span>
          <div class="dev-row">
            <div class="dev-select">
              <M3Select
                value={prefs.outputDeviceName ?? ''}
                options={deviceOptions}
                onChange={(v) => patch({ outputDeviceName: v || null })}
              />
            </div>
            <button class="icon-btn" onclick={onRefreshDevices} title="Refresh">
              <Icon name="refresh" size={18} />
            </button>
          </div>
        </div>

        <div class="row-control">
          <span class="lbl">{t.prefs.closeBehavior}</span>
          <M3Segmented
            value={prefs.closeBehavior}
            options={[
              { value: 'ASK', label: t.prefs.closeAsk },
              { value: 'EXIT', label: t.prefs.closeExit },
              { value: 'TRAY', label: t.prefs.closeTray },
            ]}
            onChange={(v) =>
              patch({
                closeBehavior: v as CloseBehavior,
                closeToTray: v === 'TRAY',
              })}
          />
        </div>

        <M3Switch
          checked={prefs.volumeNormalization}
          label={t.prefs.normalization}
          onChange={(v) => patch({ volumeNormalization: v })}
        />

        <M3Switch
          checked={prefs.autoplayRadio}
          label={t.prefs.autoplayRadio}
          onChange={(v) => patch({ autoplayRadio: v })}
        />

        <M3Switch
          checked={prefs.gaplessEnabled ?? true}
          label={t.prefs.gaplessPlayback}
          onChange={(v) => patch({ gaplessEnabled: v })}
        />

        <div class="row-control">
          <span class="lbl">{t.prefs.crossfadeDuration}</span>
          <M3Segmented
            value={String(prefs.crossfadeSeconds ?? 0)}
            compact
            options={[
              { value: '0', label: t.prefs.crossfadeOff },
              { value: '2', label: '2s' },
              { value: '4', label: '4s' },
              { value: '6', label: '6s' },
              { value: '8', label: '8s' },
            ]}
            onChange={(v) => patch({ crossfadeSeconds: Number(v) })}
          />
        </div>

        <M3Switch
          checked={prefs.discordOrSmtc}
          label={t.prefs.smtcIntegration}
          onChange={(v) => patch({ discordOrSmtc: v })}
        />
      </section>

      <section class="surface-tonal sec-card">
        <div class="sec-head-line">
          <Icon name="tune" size={18} />
          <h2>{t.equalizer}</h2>
        </div>

        <M3Switch
          checked={eqState.enabled}
          label={t.eqEnabled}
          onChange={(v) => patchEq({ enabled: v })}
        />

        <div class="eq-presets">
          {#each eqPresets as preset}
            <button
              type="button"
              class="eq-preset-btn"
              class:active={eqState.preset.toUpperCase() === preset.id}
              onclick={() => patchEq({ enabled: true, preset: preset.id, bandsDb: [...preset.bands], bassBoost: preset.bass })}
            >
              {preset.label}
            </button>
          {/each}
          {#each prefs.customEqPresets ?? [] as cp (cp.id)}
            <button
              type="button"
              class="eq-preset-btn"
              class:active={eqState.preset === cp.id}
              onclick={() =>
                patchEq({
                  enabled: true,
                  preset: cp.id,
                  bandsDb: [...cp.bandsDb],
                  bassBoost: cp.bassBoost,
                  reverbAmount: cp.reverbAmount ?? 0,
                  spatialWidth: cp.spatialWidth ?? 0,
                  speed: cp.speed,
                })}
            >
              {cp.name}
            </button>
          {/each}
        </div>

        <div class="eq-bands">
          {#each eqBandLabels as bandLbl, i}
            {@const dbVal = eqState.bandsDb?.[i] ?? 0}
            <div class="eq-band-col">
              <span class="eq-db">{dbVal > 0 ? `+${dbVal.toFixed(1)}` : dbVal.toFixed(1)}</span>
              <M3Slider
                vertical
                value={dbVal}
                min={-12}
                max={12}
                step={0.5}
                ariaLabel={bandLbl}
                formatTooltip={(v) => `${v > 0 ? '+' : ''}${v.toFixed(1)} dB`}
                onInput={(v) => updateEqBandPreview(i, v)}
                onChange={(v) => updateEqBandCommit(i, v)}
              />
              <span class="lbl">{bandLbl}</span>
            </div>
          {/each}
        </div>

        <div class="row-control">
          <span class="lbl">{t.eqBassBoost}: {Math.round((eqState.bassBoost ?? 0) * 100)}%</span>
          <M3Slider
            value={eqState.bassBoost ?? 0}
            min={0}
            max={1}
            step={0.05}
            ariaLabel={t.eqBassBoost}
            formatTooltip={(v) => `${Math.round(v * 100)}%`}
            onInput={(v) => applyEqPreview({ enabled: true, preset: 'CUSTOM', bassBoost: v })}
            onChange={(v) => patchEq({ enabled: true, preset: 'CUSTOM', bassBoost: v })}
          />
        </div>

        <div class="row-control">
          <span class="lbl">{t.eqSpatial}: {Math.round((eqState.spatialWidth ?? 0) * 100)}%</span>
          <M3Slider
            value={eqState.spatialWidth ?? 0}
            min={0}
            max={1}
            step={0.05}
            ariaLabel={t.eqSpatial}
            formatTooltip={(v) => `${Math.round(v * 100)}%`}
            onInput={(v) => applyEqPreview({ enabled: true, preset: 'CUSTOM', spatialWidth: v })}
            onChange={(v) => patchEq({ enabled: true, preset: 'CUSTOM', spatialWidth: v })}
          />
        </div>

        <div class="row-control">
          <span class="lbl">{t.eqReverb}: {Math.round((eqState.reverbAmount ?? 0) * 100)}%</span>
          <M3Slider
            value={eqState.reverbAmount ?? 0}
            min={0}
            max={1}
            step={0.05}
            ariaLabel={t.eqReverb}
            formatTooltip={(v) => `${Math.round(v * 100)}%`}
            onInput={(v) => applyEqPreview({ enabled: true, preset: 'CUSTOM', reverbAmount: v })}
            onChange={(v) => patchEq({ enabled: true, preset: 'CUSTOM', reverbAmount: v })}
          />
        </div>

        <div class="row-control">
          <span class="lbl">{t.eqSpeed}: {(eqState.speed ?? 1).toFixed(2)}x</span>
          <div class="eq-presets">
            {#each speedOptions as sp}
              <button
                type="button"
                class="eq-preset-btn"
                class:active={Math.abs((eqState.speed ?? 1) - sp) < 0.02}
                onclick={() => patchEq({ speed: sp })}
              >
                {sp}x
              </button>
            {/each}
          </div>
        </div>
      </section>

      <section class="surface-tonal sec-card">
        <h2>{t.settingsSections.network}</h2>

        <div class="row-control">
          <span class="lbl">{t.prefs.proxyMode}</span>
          <M3Segmented
            value={draftProxy.mode}
            options={[
              { value: 'SYSTEM', label: t.prefs.proxySystem },
              { value: 'DIRECT', label: t.prefs.proxyDirect },
              { value: 'HTTP', label: t.prefs.proxyHttp },
              { value: 'SOCKS5', label: t.prefs.proxySocks5 },
            ]}
            onChange={(v) => (draftProxy = { ...draftProxy, mode: v as ProxyMode })}
          />
        </div>

        {#if draftProxy.mode === 'HTTP' || draftProxy.mode === 'SOCKS5'}
          <div class="proxy-fields">
            <input
              class="text-input"
              placeholder={t.prefs.proxyHost}
              bind:value={draftProxy.host}
            />
            <input
              class="text-input port"
              type="number"
              min="1"
              max="65535"
              placeholder={t.prefs.proxyPort}
              bind:value={draftProxy.port}
            />
            <input
              class="text-input"
              placeholder={t.prefs.proxyUser}
              bind:value={draftProxy.username}
            />
            <input
              class="text-input"
              type="password"
              placeholder={t.prefs.proxyPass}
              bind:value={draftProxy.password}
            />
          </div>
        {/if}

        <div class="net-actions">
          <button class="btn-tonal" onclick={handleTestProxy} disabled={proxyTestState.loading}>
            <Icon name="wifi" size={16} />
            <span>{t.prefs.testConnection}</span>
          </button>
          <button class="btn-filled" onclick={handleApplyProxy} disabled={proxyTestState.loading}>
            <span>{t.prefs.applyProxy}</span>
          </button>
        </div>

        {#if proxyTestState.text}
          <div class="net-msg" class:err={proxyTestState.isErr}>{proxyTestState.text}</div>
        {/if}
      </section>
    </div>

    <div class="settings-col">
      <section class="surface-tonal sec-card">
        <h2>{t.settingsSections.appearance}</h2>

        <div class="row-control">
          <span class="lbl">{t.prefs.surfaceStyle}</span>
          <M3Segmented
            value={prefs.surfaceStyle}
            options={[
              { value: 'MATERIAL3_EXPRESSIVE', label: t.prefs.surfaceMd3 },
              { value: 'LIQUID_GLASS', label: t.prefs.surfaceGlass },
            ]}
            onChange={(v) => patch({ surfaceStyle: v as SurfaceStyle })}
          />
        </div>

        <div class="row-control">
          <span class="lbl">{t.prefs.themeMode}</span>
          <M3Segmented
            value={prefs.themeMode}
            options={[
              { value: 'SYSTEM', label: t.prefs.themeSystem },
              { value: 'LIGHT', label: t.prefs.themeLight },
              { value: 'DARK', label: t.prefs.themeDark },
              { value: 'AMOLED', label: t.prefs.themeAmoled },
            ]}
            onChange={(v) => patch({ themeMode: v as ThemeMode })}
          />
        </div>

        <div class="row-control">
          <span class="lbl">{t.prefs.paletteSource}</span>
          <M3Segmented
            value={prefs.paletteSource}
            options={[
              { value: 'DYNAMIC_ALBUM_ART', label: t.prefs.paletteDynamic },
              { value: 'DEFAULT_SEED', label: t.prefs.paletteDefault },
              { value: 'CUSTOM_SEED', label: t.prefs.paletteCustom },
            ]}
            onChange={(v) => patch({ paletteSource: v as PaletteSource })}
          />
        </div>

        {#if prefs.paletteSource === 'CUSTOM_SEED'}
          <div class="row-control">
            <span class="lbl">{t.prefs.customColor}</span>
            <div class="swatches">
              {#each presetColors as hex}
                <button
                  class="swatch"
                  class:picked={prefs.customSeedHex.toUpperCase() === hex}
                  style="background:{hex};"
                  onclick={() => patch({ customSeedHex: hex })}
                  aria-label={hex}
                ></button>
              {/each}
              <M3ColorPicker
                value={prefs.customSeedHex}
                onChange={(hex) => patch({ customSeedHex: hex })}
              />
            </div>
          </div>
        {/if}

        <div class="row-control">
          <span class="lbl">{t.prefs.appIcon}</span>
          <div class="icon-grid">
            <button
              type="button"
              class="icon-opt state-layer"
              class:selected={prefs.appIcon === 'AUTO_THEME'}
              onclick={() => patch({ appIcon: 'AUTO_THEME' })}
            >
              <div class="icon-auto-badge">
                <Icon name="sparkles" size={18} />
              </div>
              <span>{t.prefs.iconAuto}</span>
            </button>
            {#each [
              ['M3_EXPRESSIVE', t.prefs.iconExpressive],
              ['AURORA_GLASS', t.prefs.iconAurora],
              ['VINYL_STUDIO', t.prefs.iconVinyl],
              ['ARCTIC_FROST', t.prefs.iconFrost],
            ] as [style, label]}
              {@const iconStyle = style as Exclude<AppIconStyle, 'AUTO_THEME'>}
              <button
                type="button"
                class="icon-opt state-layer"
                class:selected={prefs.appIcon === iconStyle}
                onclick={() => patch({ appIcon: iconStyle })}
              >
                <img src={APP_ICON_ASSETS[iconStyle]} width="34" height="34" alt={label} />
                <span>{label}</span>
              </button>
            {/each}
          </div>
        </div>

        <M3Switch
          checked={prefs.winterTheme}
          label={t.prefs.winterTheme}
          onChange={(v) => patch({ winterTheme: v })}
        />

        <div class="cursor-toggle-wrap">
          <M3Switch
            checked={prefs.customCursor ?? false}
            label={t.prefs.customCursor}
            onChange={(v) => patch({ customCursor: v })}
          />
          <span class="sec-sub cursor-hint">{t.prefs.customCursorDesc}</span>
        </div>

        <M3Switch
          checked={prefs.windowMica}
          label={t.prefs.windowMica}
          onChange={(v) => patch({ windowMica: v })}
        />

        <M3Switch
          checked={prefs.launchAnimation}
          label={t.prefs.launchAnimation}
          onChange={(v) => patch({ launchAnimation: v })}
        />
      </section>

      <section class="surface-tonal sec-card">
        <h2>{t.settingsSections.storage}</h2>

        <div class="row-control">
          <span class="lbl">{t.prefs.downloadFolder}</span>
          <div class="dl-folder-row">
            <div class="folder-path line-clamp-1" title={prefs.downloadDir || defaultDownloadDir}>
              {prefs.downloadDir || defaultDownloadDir || '...'}
            </div>
            <button type="button" class="btn-tonal" onclick={handlePickDownloadFolder}>
              <Icon name="folder" size={16} />
              <span>{t.prefs.chooseFolder}</span>
            </button>
            <button
              type="button"
              class="btn-tonal"
              onclick={() => void ipc.openDownloadsFolder()}
              title={t.prefs.openFolder}
            >
              <span>{t.prefs.openFolder}</span>
            </button>
          </div>
        </div>

        <div class="row-control">
          <span class="lbl">{t.prefs.downloadFormat}</span>
          <M3Segmented
            value={prefs.downloadFormat}
            compact
            options={[
              { value: 'MP3', label: t.prefs.formatMp3 },
              { value: 'ORIGINAL', label: t.prefs.formatOriginal },
            ]}
            onChange={(v) => patch({ downloadFormat: v as DownloadFormat })}
          />
        </div>

        <M3Switch
          checked={prefs.downloadSubfolders}
          label={t.prefs.downloadSubfolders}
          onChange={(v) => patch({ downloadSubfolders: v })}
        />

        {#if prefs.downloadFormat === 'MP3'}
          <M3Switch
            checked={prefs.downloadEmbedCover}
            label={t.prefs.downloadEmbedCover}
            onChange={(v) => patch({ downloadEmbedCover: v })}
          />
        {/if}

        <div class="row-control">
          <span class="lbl">{t.prefs.cacheAudioMode}</span>
          <M3Segmented
            value={prefs.cacheAudioMode}
            compact
            options={[
              { value: 'OFF', label: t.prefs.cacheAudioOff },
              { value: 'LIKED_ONLY', label: t.prefs.cacheAudioLiked },
              { value: 'ALL', label: t.prefs.cacheAudioAll },
            ]}
            onChange={(v) =>
              patch({
                cacheAudioMode: v as CacheAudioMode,
                cacheConfigured: true,
              })}
          />
        </div>

        {#if prefs.cacheAudioMode !== 'OFF'}
          <div class="row-control">
            <span class="lbl">{t.prefs.cacheLimitMb}</span>
            <M3Segmented
              value={String(prefs.cacheMaxMb > 0 ? prefs.cacheMaxMb : 512)}
              compact
              options={[
                { value: '256', label: '256 MB' },
                { value: '512', label: '512 MB' },
                { value: '1024', label: '1 GB' },
                { value: '2048', label: '2 GB' },
              ]}
              onChange={(v) => patch({ cacheMaxMb: Number(v), cacheConfigured: true })}
            />
          </div>
        {/if}

        <M3Switch
          checked={prefs.cacheLyrics}
          label={t.prefs.cacheLyrics}
          onChange={(v) => patch({ cacheLyrics: v, cacheConfigured: true })}
        />

        <M3Switch
          checked={prefs.prefetchClips}
          label={t.prefs.prefetchClips}
          onChange={(v) => patch({ prefetchClips: v, cacheConfigured: true })}
        />

        <div class="cache-row">
          <div>
            <div class="lbl">{t.prefs.cacheUsed}</div>
            <div class="cache-val">{(cacheSizeBytes / (1024 * 1024)).toFixed(1)} MB</div>
          </div>
          <div class="cache-btns">
            <button class="btn-tonal" onclick={() => void ipc.openCacheFolder()}>
              <Icon name="folder" size={16} />
              <span>{t.prefs.openCacheFolder}</span>
            </button>
            <button class="btn-tonal" onclick={handleClearLyricsCache}>
              <span>{t.prefs.clearLyricsCache}</span>
            </button>
            <button class="btn-tonal" onclick={handleClearCache}>
              <Icon name="trash" size={16} />
              <span>{t.prefs.clearCache}</span>
            </button>
          </div>
        </div>
        {#if cacheNotice}
          <div class="net-msg">{cacheNotice}</div>
        {/if}
      </section>

      <section class="surface-tonal sec-card">
        <h2>{t.lyrics}</h2>

        <div class="row-control">
          <span class="lbl">{t.lyricsSourcesEnabled}</span>
          <div class="eq-presets">
            {#each [
              { id: 'YTM' as LyricsProvider, label: 'YouTube Music' },
              { id: 'LRCLIB' as LyricsProvider, label: 'LRCLIB' },
              { id: 'NETEASE' as LyricsProvider, label: 'NetEase' },
              { id: 'LYRICS_OVH' as LyricsProvider, label: 'Lyrics.ovh' },
            ] as src}
              {@const active = enabledOnlineSources.includes(src.id)}
              <button
                type="button"
                class="eq-preset-btn"
                class:active
                onclick={() => toggleOnlineSource(src.id)}
              >
                {#if active}✓ {/if}{src.label}
              </button>
            {/each}
          </div>
        </div>
      </section>

      <section class="surface-tonal sec-card">
        <div class="sec-head">
          <div class="sec-head-line">
            <Icon name="qrCode" size={18} />
            <h2>{t.syncTitle}</h2>
          </div>
          <button class="icon-btn sm" onclick={() => void refreshLanSync(false)} title={t.retry}>
            <Icon name="refresh" size={16} />
          </button>
        </div>
        <p class="sec-sub">{t.syncDesc}</p>

        {#if pairingInfo}
          <div class="sync-qr-card surface-highest">
            <div class="sync-qr-svg" aria-label={t.syncQrTitle}>
              {@html pairingInfo.qrSvg}
            </div>
            <div class="sync-qr-info">
              <div class="sync-peer-name">{t.syncQrTitle}</div>
              <p class="sec-sub">{t.syncQrDesc}</p>
              <div class="sync-code-row">
                <span class="sync-code-pill">
                  {pairingInfo.code.slice(0, 3)} {pairingInfo.code.slice(3)}
                </span>
                <button
                  class="btn-tonal sm-btn"
                  disabled={syncBusy}
                  onclick={() => void refreshLanSync(true)}
                >
                  <Icon name="refresh" size={14} />
                  <span>{t.syncRefreshCode}</span>
                </button>
              </div>
            </div>
          </div>
        {/if}

        {#if syncSelf}
          <div class="sync-self surface-highest">
            <div class="sync-self-left">
              <div class="sync-peer-name">{syncSelf.deviceName} ({t.syncThisDevice})</div>
              <div class="sync-peer-meta">
                {syncSelf.ip}:{syncSelf.port}
                {#if syncSelf.candidateIps && syncSelf.candidateIps.length > 1}
                  · +{syncSelf.candidateIps.length - 1} IP
                {/if}
              </div>
            </div>
            <span class="sync-badge">{syncSelf.platform.toUpperCase()}</span>
          </div>
        {/if}

        <div class="sync-inputs-stack">
          <div class="dl-folder-row">
            <input
              class="text-input sync-addr-input"
              type="text"
              inputmode="numeric"
              maxlength="7"
              placeholder={t.syncCodePlaceholder}
              bind:value={syncCodeInput}
              onkeydown={(e) => e.key === 'Enter' && void handlePairByCode()}
            />
            <button class="btn-filled sm-btn" disabled={syncBusy} onclick={() => void handlePairByCode()}>
              <Icon name="link" size={15} />
              <span>{t.syncCodeBtn}</span>
            </button>
          </div>

          <div class="dl-folder-row">
            <input
              class="text-input sync-addr-input"
              type="text"
              placeholder={t.syncManualPlaceholder}
              bind:value={syncManualAddr}
              onkeydown={(e) => e.key === 'Enter' && void handleProbeManualPeer()}
            />
            <button class="btn-tonal sm-btn" disabled={syncBusy} onclick={() => void handleProbeManualPeer()}>
              <Icon name="devices" size={15} />
              <span>{t.syncConnectBtn}</span>
            </button>
          </div>
        </div>

        {#if syncPeers.length === 0}
          <div class="sync-empty">{t.syncNoPeers}</div>
        {:else}
          <div class="sync-peer-list">
            {#each syncPeers as peer (peer.deviceId)}
              <div class="sync-peer-card surface-highest">
                <div class="sync-peer-top">
                  <div>
                    <div class="sync-peer-name">{peer.deviceName}</div>
                    <div class="sync-peer-meta">
                      {peer.ip}:{peer.port}
                      {#if peer.currentTrackTitle}
                        · {peer.currentTrackTitle}
                      {/if}
                    </div>
                  </div>
                  <span class="sync-badge">{peer.platform.toUpperCase()}</span>
                </div>
                <div class="sync-peer-actions">
                  <button class="btn-filled sm-btn" disabled={syncBusy} onclick={() => void handleHandoffSend(peer.deviceId)}>
                    <Icon name="devices" size={14} />
                    <span>{t.syncSendHandoff}</span>
                  </button>
                  <button class="btn-tonal sm-btn" disabled={syncBusy} onclick={() => void handleHandoffPull(peer.deviceId)}>
                    <span>{t.syncPullHandoff}</span>
                  </button>
                  <button class="btn-tonal sm-btn" disabled={syncBusy} onclick={() => void handleSyncBundle(peer.deviceId, true)}>
                    <span>{t.syncPushBundle}</span>
                  </button>
                  <button class="btn-tonal sm-btn" disabled={syncBusy} onclick={() => void handleSyncBundle(peer.deviceId, false)}>
                    <span>{t.syncPullBundle}</span>
                  </button>
                  {#if syncSelf?.hasAccount}
                    <button class="btn-tonal sm-btn" disabled={syncBusy} onclick={() => void handleShareAccount(peer.deviceId)}>
                      <Icon name="shield" size={14} />
                      <span>{t.syncShareAccount}</span>
                    </button>
                  {/if}
                </div>
              </div>
            {/each}
          </div>
        {/if}

        {#if syncNotice}
          <div class="net-msg sync-pop-msg" class:err={syncNotice.isErr}>
            <Icon name={syncNotice.isErr ? 'close' : 'checkCircle'} size={15} />
            <span>{syncNotice.text}</span>
          </div>
        {/if}
      </section>
    </div>
  </div>
</div>

<style>
  .settings-page {
    height: 100%;
    padding: 20px 28px 36px 28px;
  }

  :root[data-surface='glass'] .settings-page {
    padding: 72px 24px 118px 104px;
  }

  :root[data-surface='glass'] .settings-page::-webkit-scrollbar-track {
    margin-block: 68px 110px;
  }

  h1 {
    margin: 0 0 18px 0;
    font-size: 28px;
    font-weight: 800;
    letter-spacing: -0.025em;
  }

  .settings-grid {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    align-items: start;
    gap: 18px;
  }

  .settings-col {
    display: flex;
    flex-direction: column;
    gap: 18px;
    min-width: 0;
  }

  @media (max-width: 940px) {
    .settings-grid {
      grid-template-columns: 1fr;
    }
  }

  .sec-card {
    min-width: 0;
    padding: 22px;
    display: flex;
    flex-direction: column;
    gap: 15px;
    border-radius: 26px;
  }

  .sec-card:focus-within {
    position: relative;
    z-index: 12;
  }

  h2 {
    margin: 0;
    font-size: 15px;
    font-weight: 700;
    letter-spacing: 0.01em;
    color: var(--md-primary);
  }

  .row-control {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 8px;
  }

  .row-control.inline {
    flex-direction: row;
    align-items: center;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: 12px;
  }

  .two-col-selects {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(175px, 1fr));
    gap: 12px;
  }

  .two-col-selects .row-control {
    align-items: stretch;
  }

  .cache-btns {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 8px;
  }

  .lbl {
    font-size: 12.5px;
    font-weight: 600;
    color: var(--md-on-surface-variant);
  }

  .text-input {
    height: 42px;
    padding: 0 14px;
    border-radius: 14px;
    background: var(--md-surface-highest);
    border: 1px solid transparent;
    color: var(--md-on-surface);
    font-size: 13px;
    transition: border-color 160ms var(--spring-effects), background-color 160ms var(--spring-effects);
  }

  :root[data-surface='glass'] .text-input,
  :root[data-surface='glass'] .folder-path,
  :root[data-surface='glass'] .icon-opt {
    background: rgba(255, 255, 255, 0.08);
    border-color: rgba(255, 255, 255, 0.12);
  }

  :root[data-theme='light'][data-surface='glass'] .text-input,
  :root[data-theme='light'][data-surface='glass'] .folder-path,
  :root[data-theme='light'][data-surface='glass'] .icon-opt {
    background: rgba(255, 255, 255, 0.62);
    border-color: rgba(20, 16, 48, 0.08);
  }

  .text-input:focus {
    border-color: var(--md-primary);
  }

  .dev-row {
    display: flex;
    gap: 8px;
    align-items: center;
  }

  .dev-select {
    flex: 1;
    min-width: 0;
  }

  .swatches {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 8px;
  }

  .swatch {
    width: 28px;
    height: 28px;
    border-radius: 50%;
    border: 2px solid transparent;
    transition: transform 220ms var(--spring-spatial);
  }

  .swatch.picked {
    border-color: var(--md-on-surface);
    transform: scale(1.14);
  }

  .icon-grid {
    display: grid;
    grid-template-columns: repeat(5, minmax(0, 1fr));
    gap: 8px;
  }

  .icon-opt {
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 6px;
    padding: 10px 6px;
    border-radius: 16px;
    background: var(--md-surface-highest);
    border: 1.5px solid transparent;
    color: var(--md-on-surface-variant);
    font-size: 11.5px;
    font-weight: 600;
    transition:
      border-color 180ms var(--spring-effects),
      background-color 180ms var(--spring-effects),
      transform 200ms var(--spring-spatial),
      color 180ms var(--spring-effects);
  }

  .icon-opt:hover {
    transform: translateY(-2px);
    color: var(--md-on-surface);
  }

  .icon-opt.selected {
    border-color: var(--md-primary);
    background: color-mix(in srgb, var(--md-primary-container) 55%, var(--md-surface-highest));
    color: var(--md-on-surface);
  }

  .icon-opt img {
    border-radius: 9px;
    display: block;
  }

  .icon-auto-badge {
    width: 34px;
    height: 34px;
    border-radius: 10px;
    background: color-mix(in srgb, var(--md-primary) 20%, transparent);
    color: var(--md-primary);
    display: flex;
    align-items: center;
    justify-content: center;
  }

  .dl-folder-row {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-wrap: wrap;
  }

  .folder-path {
    flex: 1;
    min-width: 180px;
    padding: 9px 12px;
    border-radius: 12px;
    background: var(--md-surface-highest);
    font-size: 12px;
    color: var(--md-on-surface-variant);
  }

  .proxy-fields {
    display: grid;
    grid-template-columns: 1fr 100px;
    gap: 8px;
  }

  .net-actions {
    display: flex;
    gap: 10px;
  }

  .net-msg {
    font-size: 12.5px;
    padding: 9px 12px;
    border-radius: 12px;
    background: color-mix(in srgb, var(--md-primary) 16%, transparent);
    color: var(--md-primary);
  }

  .net-msg.err {
    background: var(--md-error-container);
    color: var(--md-on-error-container);
  }

  .cache-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
  }

  .cache-val {
    font-size: 19px;
    font-weight: 700;
    margin-top: 2px;
  }

  .eq-presets {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
  }

  .eq-preset-btn {
    border: 1px solid var(--md-outline-variant);
    background: var(--md-surface-highest);
    color: var(--md-on-surface-variant);
    padding: 6px 12px;
    border-radius: 999px;
    font-size: 12px;
    font-weight: 600;
    cursor: pointer;
    transition: all 0.18s ease;
  }

  .eq-preset-btn.active {
    background: var(--md-primary);
    color: var(--md-on-primary);
    border-color: var(--md-primary);
  }

  .eq-bands {
    display: grid;
    grid-template-columns: repeat(5, minmax(0, 1fr));
    gap: 10px;
    padding: 8px 4px;
  }

  .eq-band-col {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 6px;
  }

  .eq-db {
    font-size: 11px;
    font-variant-numeric: tabular-nums;
    color: var(--md-primary);
    font-weight: 700;
  }

  .sec-sub {
    margin: -6px 0 0 0;
    font-size: 12.5px;
    color: var(--md-on-surface-variant);
    line-height: 1.4;
  }

  .sync-self,
  .sync-peer-card {
    padding: 12px 14px;
    border-radius: 16px;
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  .sync-self,
  .sync-peer-top {
    display: flex;
    flex-direction: row;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
  }

  .sync-peer-name {
    font-size: 13.5px;
    font-weight: 700;
    color: var(--md-on-surface);
  }

  .sync-peer-meta {
    font-size: 12px;
    color: var(--md-on-surface-variant);
  }

  .sync-badge {
    font-size: 10.5px;
    font-weight: 700;
    letter-spacing: 0.04em;
    padding: 3px 9px;
    border-radius: 999px;
    background: color-mix(in srgb, var(--md-primary) 18%, transparent);
    color: var(--md-primary);
    flex-shrink: 0;
  }

  .sync-addr-input {
    flex: 1;
    min-width: 160px;
  }

  .sync-empty {
    font-size: 12.5px;
    color: var(--md-on-surface-variant);
    padding: 4px 2px;
  }

  .sync-peer-list {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  .sync-peer-actions {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
  }

  .sm-btn {
    padding: 6px 11px;
    font-size: 12px;
  }

  .eq-preset-btn.active {
    background: var(--md-primary-container);
    color: var(--md-on-primary-container);
    border-color: var(--md-primary);
  }

  .sec-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
  }

  .sec-head-line {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    color: var(--md-primary);
  }

  .sec-head-line h2 {
    color: var(--md-on-surface);
  }

  .cursor-toggle-wrap {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  .cursor-hint {
    margin: 0;
    padding-left: 2px;
  }

  .surface-highest {
    background: var(--md-surface-highest);
    border-radius: 16px;
  }

  :root[data-surface='glass'] .surface-highest {
    background: color-mix(in srgb, var(--md-on-surface) 7%, transparent);
    box-shadow: inset 0 1px 0 rgba(255, 255, 255, 0.14);
  }

  .sync-qr-card {
    display: flex;
    align-items: center;
    gap: 16px;
    padding: 14px;
    flex-wrap: wrap;
    animation: sync-pop-in 320ms var(--spring-spatial, cubic-bezier(0.2, 0, 0, 1));
  }

  .sync-qr-svg {
    width: 112px;
    height: 112px;
    padding: 8px;
    border-radius: 16px;
    background: #ffffff;
    box-shadow: 0 6px 18px rgba(0, 0, 0, 0.18);
    flex-shrink: 0;
    display: flex;
    align-items: center;
    justify-content: center;
  }

  .sync-qr-svg :global(svg) {
    width: 100%;
    height: 100%;
    display: block;
  }

  .sync-qr-info {
    flex: 1;
    min-width: 180px;
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .sync-qr-info .sec-sub {
    margin: 0;
  }

  .sync-code-row {
    display: flex;
    align-items: center;
    gap: 10px;
    flex-wrap: wrap;
  }

  .sync-code-pill {
    font-size: 20px;
    font-weight: 800;
    letter-spacing: 0.12em;
    font-variant-numeric: tabular-nums;
    padding: 6px 14px;
    border-radius: 12px;
    background: color-mix(in srgb, var(--md-primary) 18%, transparent);
    color: var(--md-primary);
  }

  .sync-inputs-stack {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .sync-pop-msg {
    display: flex;
    align-items: center;
    gap: 8px;
    animation: sync-pop-in 260ms var(--spring-spatial, cubic-bezier(0.2, 0, 0, 1));
  }

  @keyframes sync-pop-in {
    from { opacity: 0; transform: translateY(6px) scale(0.98); }
    to { opacity: 1; transform: translateY(0) scale(1); }
  }
</style>
