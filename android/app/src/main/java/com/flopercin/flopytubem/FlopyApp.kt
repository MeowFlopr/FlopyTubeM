package com.flopercin.flopytubem

import android.app.Application
import android.os.Environment
import android.util.Log
import coil3.ImageLoader
import coil3.PlatformContext
import coil3.SingletonImageLoader
import coil3.disk.DiskCache
import coil3.memory.MemoryCache
import coil3.request.crossfade
import com.flopercin.flopytubem.core.BotGuardHost
import com.flopercin.flopytubem.core.NativeBridge
import okio.Path.Companion.toOkioPath
import java.io.File

class FlopyApp : Application(), SingletonImageLoader.Factory {
    lateinit var botGuardHost: BotGuardHost
        private set

    private lateinit var nativeBridge: NativeBridge

    override fun newImageLoader(context: PlatformContext): ImageLoader {
        return ImageLoader.Builder(context)
            .memoryCache {
                MemoryCache.Builder()
                    .maxSizePercent(context, 0.20)
                    .build()
            }
            .diskCache {
                DiskCache.Builder()
                    .directory(File(cacheDir, "coil_image_cache").toOkioPath())
                    .maxSizeBytes(128L * 1024L * 1024L)
                    .build()
            }
            .crossfade(220)
            .build()
    }

    override fun onCreate() {
        super.onCreate()
        instance = this
        botGuardHost = BotGuardHost(applicationContext)
        nativeBridge = NativeBridge { reqId, fnName, argJson ->
            botGuardHost.evaluate(reqId, fnName, argJson)
        }

        val musicDir = getExternalFilesDir(Environment.DIRECTORY_MUSIC)
            ?: File(filesDir, "downloads")
        if (!musicDir.exists()) {
            musicDir.mkdirs()
        }

        val initRes = NativeBridge.nativeInit(
            context = applicationContext,
            filesDir = filesDir.absolutePath,
            cacheDir = cacheDir.absolutePath,
            downloadDir = musicDir.absolutePath,
            bridge = nativeBridge,
        )
        Log.i("FlopyApp", "nativeInit result: $initRes")
        botGuardHost.ensureStarted()
    }

    companion object {
        @Volatile
        lateinit var instance: FlopyApp
            private set
    }
}
