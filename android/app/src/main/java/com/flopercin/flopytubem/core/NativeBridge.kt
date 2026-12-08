package com.flopercin.flopytubem.core

import android.content.Context

class NativeBridge(
    private val botGuardInvoker: (requestId: Long, fnName: String, argJson: String) -> Unit,
) {
    companion object {
        init {
            System.loadLibrary("flopy_android")
        }

        @JvmStatic
        external fun nativeInit(
            context: Context,
            filesDir: String,
            cacheDir: String,
            downloadDir: String,
            bridge: NativeBridge,
        ): String

        @JvmStatic
        external fun nativeInvoke(command: String, argsJson: String): String

        @JvmStatic
        external fun nativeBotGuardReady()

        @JvmStatic
        external fun nativeBotGuardSubmit(requestId: Long, ok: Boolean, payload: String)
    }

    // Invoked from Rust via JNI
    fun callBotGuard(requestId: Long, fnName: String, argJson: String) {
        botGuardInvoker(requestId, fnName, argJson)
    }
}
