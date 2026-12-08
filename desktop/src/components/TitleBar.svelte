<script lang="ts">
  import { getCurrentWindow } from '@tauri-apps/api/window';
  import defaultAppIconUrl from '../assets/app-icon.png';
  import Icon from './Icon.svelte';
  import type { AccountSession } from '../lib/types';
  import type { Translations } from '../lib/i18n';

  let {
    t,
    session,
    canGoBack,
    winterTheme = false,
    appIconSrc = defaultAppIconUrl,
    onBack,
    onOpenSearch,
    onOpenAuth,
    onToggleWinter,
  }: {
    t: Translations;
    session: AccountSession;
    canGoBack: boolean;
    winterTheme?: boolean;
    appIconSrc?: string;
    onBack: () => void;
    onOpenSearch: () => void;
    onOpenAuth: () => void;
    onToggleWinter: () => void;
  } = $props();

  const appWin = getCurrentWindow();
  let iconBurstSeq = $state(0);
  let iconAnimating = $state(false);
  let iconTimer: number | undefined;

  function triggerIconEasterEgg() {
    iconBurstSeq += 1;
    iconAnimating = true;
    if (iconTimer) clearTimeout(iconTimer);
    iconTimer = window.setTimeout(() => {
      iconAnimating = false;
    }, 780);
  }

  const isAuthed = $derived(
    Boolean(
      session.cookieHeader &&
        (session.cookieHeader.includes('SAPISID=') ||
          session.cookieHeader.includes('__Secure-3PAPISID=')),
    ),
  );
</script>

<header class="titlebar" data-tauri-drag-region>
  <div class="tb-left" data-tauri-drag-region>
    <div class="brand" data-tauri-drag-region>
      <button
        type="button"
        class="brand-logo-btn"
        class:boing={iconAnimating}
        onclick={triggerIconEasterEgg}
        aria-label={t.appName}
      >
        <img class="brand-logo" src={appIconSrc} width="24" height="24" alt="" />
        {#if iconAnimating}
          {#key iconBurstSeq}
            <span class="logo-ring" aria-hidden="true"></span>
            <span class="logo-spark s1" aria-hidden="true"></span>
            <span class="logo-spark s2" aria-hidden="true"></span>
            <span class="logo-spark s3" aria-hidden="true"></span>
            <span class="logo-spark s4" aria-hidden="true"></span>
          {/key}
        {/if}
      </button>
      <span class="brand-name" data-tauri-drag-region>{t.appName}</span>
    </div>

    {#if canGoBack}
      <button class="icon-btn back-btn" onclick={onBack} title={t.back}>
        <Icon name="back" size={18} />
      </button>
    {/if}
  </div>

  <div class="tb-center" data-tauri-drag-region>
    <button class="search-trigger" onclick={onOpenSearch}>
      <Icon name="search" size={17} />
      <span class="st-text">{t.searchPlaceholder}</span>
      <span class="st-kbd">{t.searchHint}</span>
    </button>
  </div>

  <div class="tb-right">
    <button
      class="winter-pill"
      class:active={winterTheme}
      onclick={onToggleWinter}
      title={t.prefs.winterTheme}
    >
      <Icon name="acUnit" size={16} />
    </button>

    <button class="account-pill" onclick={onOpenAuth} title={t.account}>
      {#if isAuthed && session.avatarUrl}
        <img class="acc-avatar" src={session.avatarUrl} alt="" />
      {:else}
        <span class="acc-dot" class:online={isAuthed}></span>
        <Icon name="account" size={16} filled={isAuthed} />
      {/if}
      <span class="acc-label line-clamp-1">
        {isAuthed ? session.accountName || session.accountHandle || t.auth.connected : t.auth.guest}
      </span>
    </button>

    <div class="win-controls">
      <button class="win-btn" onclick={() => appWin.minimize()} title="Minimize">
        <Icon name="minimize" size={16} />
      </button>
      <button class="win-btn" onclick={() => appWin.toggleMaximize()} title="Maximize">
        <Icon name="maximize" size={15} />
      </button>
      <button class="win-btn close" onclick={() => appWin.close()} title="Close">
        <Icon name="close" size={16} />
      </button>
    </div>
  </div>
</header>

<style>
  .titlebar {
    height: 48px;
    flex-shrink: 0;
    display: grid;
    grid-template-columns: 1fr minmax(260px, 460px) 1fr;
    align-items: center;
    padding: 0 10px 0 16px;
    gap: 12px;
    z-index: 35;
    position: relative;
    transition:
      margin 280ms var(--spring-spatial),
      border-radius 280ms var(--spring-spatial),
      background-color 220ms var(--spring-effects);
  }

  /* In Liquid Glass mode the header floats as a translucent capsule over scrolling content */
  :root[data-surface='glass'] .titlebar {
    position: absolute;
    top: 10px;
    left: 12px;
    right: 12px;
    height: 46px;
    border-radius: 20px;
    background: color-mix(
      in srgb,
      rgba(var(--md-container-rgb), 0.44) 88%,
      rgba(var(--md-primary-rgb), 0.14)
    );
    backdrop-filter: blur(34px) saturate(205%) brightness(1.06);
    -webkit-backdrop-filter: blur(34px) saturate(205%) brightness(1.06);
    box-shadow:
      inset 0 1px 0.5px rgba(255, 255, 255, 0.26),
      inset 0 -1px 0 rgba(0, 0, 0, 0.18),
      0 10px 28px rgba(0, 0, 0, 0.24);
  }

  :root[data-theme='light'][data-surface='glass'] .titlebar {
    background: rgba(255, 255, 255, 0.56);
    box-shadow:
      inset 0 1px 0 rgba(255, 255, 255, 0.88),
      0 10px 28px rgba(28, 22, 54, 0.11);
  }

  .tb-left {
    display: flex;
    align-items: center;
    gap: 10px;
    min-width: 0;
  }

  .brand {
    display: flex;
    align-items: center;
    gap: 9px;
  }

  .brand-logo-btn {
    position: relative;
    width: 28px;
    height: 28px;
    border-radius: 9px;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    transition: transform 240ms var(--ease-smooth);
  }

  .brand-logo-btn:hover {
    transform: scale(1.08);
  }

  .brand-logo-btn:active {
    transform: scale(0.9);
  }

  .brand-logo-btn.boing .brand-logo {
    animation: logo-spin-pop 760ms var(--ease-smooth);
  }

  .brand-logo {
    border-radius: 7px;
    display: block;
    position: relative;
    z-index: 2;
  }

  .logo-ring {
    position: absolute;
    inset: -3px;
    border-radius: 50%;
    border: 2px solid var(--md-primary);
    pointer-events: none;
    animation: logo-ring-burst 700ms var(--ease-smooth) forwards;
  }

  .logo-spark {
    position: absolute;
    width: 5px;
    height: 5px;
    border-radius: 50%;
    background: var(--md-primary);
    pointer-events: none;
    z-index: 1;
  }

  .logo-spark.s1 { animation: spark-nw 680ms var(--ease-smooth) forwards; }
  .logo-spark.s2 { background: var(--md-tertiary); animation: spark-ne 680ms var(--ease-smooth) forwards; }
  .logo-spark.s3 { animation: spark-sw 680ms var(--ease-smooth) forwards; }
  .logo-spark.s4 { background: var(--md-tertiary); animation: spark-se 680ms var(--ease-smooth) forwards; }

  @keyframes logo-spin-pop {
    0% { transform: scale(1) rotate(0deg); }
    22% { transform: scale(1.26) rotate(-18deg); }
    62% { transform: scale(0.94) rotate(372deg); }
    82% { transform: scale(1.06) rotate(358deg); }
    100% { transform: scale(1) rotate(360deg); }
  }

  @keyframes logo-ring-burst {
    0% { transform: scale(0.75); opacity: 0.9; }
    100% { transform: scale(1.85); opacity: 0; }
  }

  @keyframes spark-nw {
    0% { transform: translate(0, 0) scale(1); opacity: 1; }
    100% { transform: translate(-15px, -13px) scale(0); opacity: 0; }
  }

  @keyframes spark-ne {
    0% { transform: translate(0, 0) scale(1); opacity: 1; }
    100% { transform: translate(15px, -13px) scale(0); opacity: 0; }
  }

  @keyframes spark-sw {
    0% { transform: translate(0, 0) scale(1); opacity: 1; }
    100% { transform: translate(-15px, 13px) scale(0); opacity: 0; }
  }

  @keyframes spark-se {
    0% { transform: translate(0, 0) scale(1); opacity: 1; }
    100% { transform: translate(15px, 13px) scale(0); opacity: 0; }
  }

  .brand-name {
    font-weight: 700;
    font-size: 14.5px;
    letter-spacing: -0.015em;
    color: var(--md-on-surface);
  }

  .back-btn {
    width: 30px;
    height: 30px;
  }

  .tb-center {
    display: flex;
    justify-content: center;
  }

  .search-trigger {
    width: 100%;
    height: 32px;
    padding: 0 12px;
    border-radius: var(--radius-pill);
    background: var(--md-surface-high);
    display: flex;
    align-items: center;
    gap: 8px;
    color: var(--md-on-surface-variant);
    font-size: 12.5px;
    transition:
      background-color 180ms var(--spring-effects),
      color 180ms var(--spring-effects),
      transform 240ms var(--spring-spatial);
  }

  :root[data-surface='glass'] .search-trigger {
    background: rgba(255, 255, 255, 0.09);
    box-shadow: inset 0 1px 0 rgba(255, 255, 255, 0.16);
  }

  :root[data-theme='light'][data-surface='glass'] .search-trigger {
    background: rgba(255, 255, 255, 0.62);
    box-shadow: inset 0 1px 0 rgba(255, 255, 255, 0.85);
  }

  .search-trigger:hover {
    background: var(--md-surface-highest);
    color: var(--md-on-surface);
    transform: scale(1.01);
  }

  .search-trigger:active {
    transform: scale(0.985);
  }

  .st-text {
    flex: 1;
    text-align: left;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .st-kbd {
    font-size: 10.5px;
    padding: 2px 6px;
    border-radius: 6px;
    background: color-mix(in srgb, var(--md-on-surface) 8%, transparent);
    color: var(--md-on-surface-variant);
  }

  .tb-right {
    display: flex;
    align-items: center;
    justify-content: flex-end;
    gap: 6px;
  }

  .winter-pill {
    width: 30px;
    height: 30px;
    border-radius: 999px;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    color: var(--md-on-surface-variant);
    background: transparent;
    transition:
      background-color 180ms var(--spring-effects),
      color 180ms var(--spring-effects),
      transform 280ms var(--spring-spatial);
  }

  .winter-pill:hover {
    background: color-mix(in srgb, var(--md-on-surface) 9%, transparent);
    color: var(--md-on-surface);
  }

  .winter-pill.active {
    background: color-mix(in srgb, #88d3ff 24%, transparent);
    color: #9ce0ff;
    transform: rotate(30deg);
  }

  .account-pill {
    display: flex;
    align-items: center;
    gap: 7px;
    height: 30px;
    max-width: 170px;
    padding: 0 11px 0 7px;
    border-radius: var(--radius-pill);
    background: var(--md-surface-high);
    font-size: 12px;
    font-weight: 500;
    color: var(--md-on-surface);
    transition:
      background-color 160ms var(--spring-effects),
      transform 220ms var(--spring-spatial);
  }

  :root[data-surface='glass'] .account-pill {
    background: rgba(255, 255, 255, 0.1);
    box-shadow: inset 0 1px 0 rgba(255, 255, 255, 0.16);
  }

  :root[data-theme='light'][data-surface='glass'] .account-pill {
    background: rgba(255, 255, 255, 0.62);
  }

  .account-pill:hover {
    background: var(--md-surface-highest);
  }

  .account-pill:active {
    transform: scale(0.96);
  }

  .acc-avatar {
    width: 20px;
    height: 20px;
    border-radius: 50%;
    object-fit: cover;
  }

  .acc-dot {
    width: 7px;
    height: 7px;
    border-radius: 50%;
    background: var(--md-outline);
    margin-left: 2px;
  }

  .acc-dot.online {
    background: #57d68d;
    box-shadow: 0 0 8px rgba(87, 214, 141, 0.55);
  }

  .win-controls {
    display: flex;
    align-items: center;
    gap: 2px;
  }

  .win-btn {
    width: 34px;
    height: 30px;
    border-radius: 9px;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    color: var(--md-on-surface-variant);
    transition:
      background-color 140ms var(--spring-effects),
      color 140ms var(--spring-effects),
      transform 200ms var(--spring-spatial);
  }

  .win-btn:hover {
    background: color-mix(in srgb, var(--md-on-surface) 10%, transparent);
    color: var(--md-on-surface);
  }

  .win-btn:active {
    transform: scale(0.9);
  }

  .win-btn.close:hover {
    background: #c42b1c;
    color: #ffffff;
  }
</style>
