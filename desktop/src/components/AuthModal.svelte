<script lang="ts">
  import { listen, type UnlistenFn } from '@tauri-apps/api/event';
  import { onMount } from 'svelte';
  import { fade, scale } from 'svelte/transition';
  import { quintOut } from 'svelte/easing';
  import Icon from './Icon.svelte';
  import { ipc } from '../lib/ipc';
  import type { AccountSession } from '../lib/types';
  import type { Translations } from '../lib/i18n';

  let {
    open,
    session,
    t,
    onClose,
    onSessionChanged,
  }: {
    open: boolean;
    session: AccountSession;
    t: Translations;
    onClose: () => void;
    onSessionChanged: (s: AccountSession) => void;
  } = $props();

  let tokenInput = $state('');
  let waitingWeb = $state(false);
  let statusMsg = $state<string | null>(null);
  let errorMsg = $state<string | null>(null);

  const isAuthed = $derived(
    Boolean(
      session.cookieHeader &&
        (session.cookieHeader.includes('SAPISID=') ||
          session.cookieHeader.includes('__Secure-3PAPISID=')),
    ),
  );

  onMount(() => {
    const unlisteners: UnlistenFn[] = [];
    void listen('flopy://auth-cancelled', () => {
      waitingWeb = false;
    }).then((u) => unlisteners.push(u));
    void listen('flopy://session-updated', () => {
      waitingWeb = false;
    }).then((u) => unlisteners.push(u));
    return () => {
      for (const u of unlisteners) u();
    };
  });

  $effect(() => {
    if (!open) {
      waitingWeb = false;
    }
  });

  async function startWebLogin() {
    errorMsg = null;
    statusMsg = null;
    waitingWeb = true;
    try {
      await ipc.openAuthWindow();
    } catch (err) {
      waitingWeb = false;
      errorMsg = String(err);
    }
  }

  async function handleImport() {
    errorMsg = null;
    statusMsg = null;
    try {
      const next = await ipc.importAuthToken(tokenInput);
      onSessionChanged(next);
      tokenInput = '';
      statusMsg = t.auth.connected;
    } catch (err) {
      errorMsg = String(err);
    }
  }

  async function handleExport() {
    errorMsg = null;
    try {
      const tok = await ipc.exportAuthToken();
      await navigator.clipboard.writeText(tok);
      statusMsg = t.auth.copiedToken;
    } catch (err) {
      errorMsg = String(err);
    }
  }

  async function handleLogout() {
    errorMsg = null;
    statusMsg = null;
    const next = await ipc.logoutAccount();
    onSessionChanged(next);
  }
</script>

{#if open}
  <div
    class="modal-backdrop"
    role="presentation"
    onclick={onClose}
    transition:fade={{ duration: 180 }}
  >
    <div
      class="modal-card surface-dialog"
      role="dialog"
      aria-modal="true"
      tabindex="-1"
      onclick={(e) => e.stopPropagation()}
      onkeydown={(e) => e.key === 'Escape' && onClose()}
      transition:scale={{ duration: 240, start: 0.92, opacity: 0, easing: quintOut }}
    >
      <div class="modal-head">
        <h3>{t.auth.title}</h3>
        <button class="icon-btn" onclick={onClose}>
          <Icon name="close" size={18} />
        </button>
      </div>

      <div class="profile-box">
        {#if isAuthed && session.avatarUrl}
          <img class="avatar" src={session.avatarUrl} alt="" />
        {:else}
          <div class="avatar fallback"><Icon name="account" size={24} /></div>
        {/if}
        <div class="p-info">
          <div class="p-name">
            {isAuthed ? session.accountName || t.auth.connected : t.auth.guest}
          </div>
          <div class="p-sub">
            {isAuthed ? session.accountHandle || 'YouTube Music' : t.auth.signInWeb}
          </div>
        </div>
      </div>

      <div class="web-actions">
        <button class="btn-filled full" onclick={startWebLogin}>
          <Icon name="account" size={17} />
          <span>{waitingWeb ? t.auth.waitingWeb : t.auth.signInWeb}</span>
        </button>
      </div>

      <div class="divider"></div>

      <div class="token-section">
        <label class="tok-label" for="tok-input">{t.auth.importExport}</label>
        <textarea
          id="tok-input"
          class="tok-input"
          rows="3"
          bind:value={tokenInput}
          placeholder={t.auth.tokenPlaceholder}
        ></textarea>
        <div class="tok-btns">
          <button class="btn-tonal" onclick={handleImport} disabled={!tokenInput.trim()}>
            <span>{t.auth.importBtn}</span>
          </button>
          {#if isAuthed}
            <button class="btn-tonal" onclick={handleExport}>
              <Icon name="copy" size={15} />
              <span>{t.auth.exportBtn}</span>
            </button>
            <button class="btn-tonal danger" onclick={handleLogout}>
              <span>{t.auth.logout}</span>
            </button>
          {/if}
        </div>
      </div>

      {#if statusMsg}
        <div class="msg ok">{statusMsg}</div>
      {/if}
      {#if errorMsg}
        <div class="msg err">{errorMsg}</div>
      {/if}
    </div>
  </div>
{/if}

<style>
  .modal-backdrop {
    position: fixed;
    inset: 0;
    background: rgba(0, 0, 0, 0.54);
    backdrop-filter: blur(10px);
    display: flex;
    align-items: center;
    justify-content: center;
    z-index: 65;
  }

  .modal-card {
    width: min(490px, 92vw);
    padding: 24px;
    display: flex;
    flex-direction: column;
    gap: 16px;
    border-radius: 28px;
  }

  .modal-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
  }

  .modal-head h3 {
    margin: 0;
    font-size: 19px;
    font-weight: 700;
  }

  .profile-box {
    display: flex;
    align-items: center;
    gap: 14px;
    padding: 12px 14px;
    border-radius: 20px;
    background: var(--md-surface-high);
  }

  :root[data-surface='glass'] .profile-box {
    background: rgba(255, 255, 255, 0.08);
  }

  .avatar {
    width: 46px;
    height: 46px;
    border-radius: 50%;
    object-fit: cover;
  }

  .avatar.fallback {
    background: var(--md-primary-container);
    color: var(--md-on-primary-container);
    display: flex;
    align-items: center;
    justify-content: center;
  }

  .p-name {
    font-size: 15px;
    font-weight: 600;
  }

  .p-sub {
    font-size: 12.5px;
    color: var(--md-on-surface-variant);
  }

  .full {
    width: 100%;
    padding: 12px 18px;
  }

  .divider {
    height: 1px;
    background: color-mix(in srgb, var(--md-outline-variant) 45%, transparent);
  }

  .token-section {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .tok-label {
    font-size: 12.5px;
    font-weight: 600;
    color: var(--md-on-surface-variant);
  }

  .tok-input {
    width: 100%;
    resize: none;
    border-radius: 16px;
    padding: 11px 13px;
    background: var(--md-surface-lowest);
    border: 1px solid color-mix(in srgb, var(--md-outline-variant) 55%, transparent);
    font-size: 12.5px;
    color: var(--md-on-surface);
    transition: border-color 160ms var(--spring-effects);
  }

  .tok-input:focus {
    border-color: var(--md-primary);
  }

  .tok-btns {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
  }

  .danger {
    background: var(--md-error-container);
    color: var(--md-on-error-container);
  }

  .msg {
    font-size: 12.5px;
    padding: 9px 12px;
    border-radius: 12px;
  }

  .msg.ok {
    background: color-mix(in srgb, var(--md-primary) 16%, transparent);
    color: var(--md-primary);
  }

  .msg.err {
    background: var(--md-error-container);
    color: var(--md-on-error-container);
  }
</style>
