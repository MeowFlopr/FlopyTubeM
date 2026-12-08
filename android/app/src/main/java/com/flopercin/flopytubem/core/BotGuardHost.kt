package com.flopercin.flopytubem.core

import android.annotation.SuppressLint
import android.content.Context
import android.os.Handler
import android.os.Looper
import android.util.Log
import android.webkit.JavascriptInterface
import android.webkit.WebSettings
import android.webkit.WebView
import android.webkit.WebViewClient
import java.util.concurrent.atomic.AtomicBoolean

class BotGuardHost(private val appContext: Context) {
    private val mainHandler = Handler(Looper.getMainLooper())
    private val initialized = AtomicBoolean(false)
    private var webView: WebView? = null
    private var pageReady = false
    private val pendingCalls = mutableListOf<Triple<Long, String, String>>()

    @SuppressLint("SetJavaScriptEnabled")
    fun ensureStarted() {
        if (!initialized.compareAndSet(false, true)) return
        mainHandler.post {
            try {
                val wv = WebView(appContext).apply {
                    settings.javaScriptEnabled = true
                    settings.domStorageEnabled = true
                    settings.cacheMode = WebSettings.LOAD_DEFAULT
                    settings.userAgentString =
                        "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36"
                    addJavascriptInterface(JsBridge(), "FlopyBgBridge")
                    webViewClient = object : WebViewClient() {
                        override fun onPageFinished(view: WebView?, url: String?) {
                            super.onPageFinished(view, url)
                            flushPending()
                        }
                    }
                }
                webView = wv
                val html = appContext.assets.open("botguard.html").bufferedReader().use { it.readText() }
                wv.loadDataWithBaseURL(
                    "https://music.youtube.com/",
                    html,
                    "text/html",
                    "utf-8",
                    null,
                )
            } catch (t: Throwable) {
                Log.e("BotGuardHost", "Failed to initialize hidden BotGuard WebView", t)
            }
        }
    }

    fun evaluate(requestId: Long, fnName: String, argJson: String) {
        ensureStarted()
        mainHandler.post {
            if (!pageReady || webView == null) {
                pendingCalls += Triple(requestId, fnName, argJson)
                return@post
            }
            dispatchToWebView(requestId, fnName, argJson)
        }
    }

    private fun flushPending() {
        if (!pageReady || webView == null) return
        val copy = pendingCalls.toList()
        pendingCalls.clear()
        copy.forEach { (id, fn, arg) -> dispatchToWebView(id, fn, arg) }
    }

    private fun dispatchToWebView(requestId: Long, fnName: String, argJson: String) {
        val script = "window.$fnName($requestId, $argJson);"
        webView?.evaluateJavascript(script, null) ?: run {
            NativeBridge.nativeBotGuardSubmit(requestId, false, "WebView unavailable")
        }
    }

    private inner class JsBridge {
        @JavascriptInterface
        fun ready() {
            mainHandler.post {
                pageReady = true
                NativeBridge.nativeBotGuardReady()
                flushPending()
            }
        }

        @JavascriptInterface
        fun submit(requestId: Long, ok: Boolean, payload: String) {
            NativeBridge.nativeBotGuardSubmit(requestId, ok, payload)
        }
    }
}
