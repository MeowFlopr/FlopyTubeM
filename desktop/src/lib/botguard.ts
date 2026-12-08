import { invoke } from '@tauri-apps/api/core';
import { BotGuardClient } from 'bgutils-js/botguard';
import type { WebPoSignalOutput } from 'bgutils-js/shared-types';
import { WebPoMinter } from 'bgutils-js/webpo';

declare global {
  interface Window {
    __flopyBgSnapshot?: (
      requestId: number,
      args: { interpreterJs: string; program: string; globalName: string },
    ) => Promise<void>;
    __flopyBgInitMinter?: (
      requestId: number,
      args: { integrityToken: string },
    ) => Promise<void>;
    __flopyBgMint?: (
      requestId: number,
      args: { contentBinding: string },
    ) => Promise<void>;
  }
}

let signalOutput: WebPoSignalOutput = [];
let minter: WebPoMinter | null = null;

async function submit(requestId: number, ok: boolean, payload: string): Promise<void> {
  try {
    await invoke('botguard_submit_result', { requestId, ok, payload });
  } catch {
    // Ignore shutdown races if backend tore down while WebView was resolving.
  }
}

export async function initBotGuardBridge(): Promise<void> {
  window.__flopyBgSnapshot = async (requestId, { interpreterJs, program, globalName }) => {
    try {
      signalOutput = [];
      minter = null;
      const g = globalThis as Record<string, unknown>;
      if (!g[globalName] && interpreterJs) {
        new Function(interpreterJs)();
      }
      const client = await BotGuardClient.create({
        program,
        globalName,
        globalObject: globalThis,
      });
      const response = await client.snapshot({ webPoSignalOutput: signalOutput });
      await submit(requestId, true, response);
    } catch (err) {
      await submit(requestId, false, err instanceof Error ? err.message : String(err));
    }
  };

  window.__flopyBgInitMinter = async (requestId, { integrityToken }) => {
    try {
      minter = await WebPoMinter.create({ integrityToken }, signalOutput);
      await submit(requestId, true, 'ok');
    } catch (err) {
      await submit(requestId, false, err instanceof Error ? err.message : String(err));
    }
  };

  window.__flopyBgMint = async (requestId, { contentBinding }) => {
    try {
      if (!minter) {
        throw new Error('WebPoMinter not initialized');
      }
      const token = await minter.mintAsWebsafeString(contentBinding);
      await submit(requestId, true, token);
    } catch (err) {
      await submit(requestId, false, err instanceof Error ? err.message : String(err));
    }
  };

  await invoke('botguard_ready');
}
