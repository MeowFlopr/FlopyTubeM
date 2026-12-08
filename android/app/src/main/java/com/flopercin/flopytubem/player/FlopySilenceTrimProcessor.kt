package com.flopercin.flopytubem.player

import androidx.media3.common.C
import androidx.media3.common.audio.AudioProcessor.AudioFormat
import androidx.media3.common.audio.AudioProcessor.UnhandledAudioFormatException
import androidx.media3.common.audio.BaseAudioProcessor
import androidx.media3.common.util.UnstableApi
import java.nio.ByteBuffer
import kotlin.math.abs
import kotlin.math.roundToInt

@UnstableApi
class FlopySilenceTrimProcessor : BaseAudioProcessor() {

    @Volatile
    var gaplessEnabled: Boolean = true

    private var channels: Int = 2
    private var sampleRate: Int = 48_000
    private var isFloatEncoding: Boolean = false
    private var minGraceFrames: Int = 19_200
    private var silentFramesRun: Int = 0
    private var skipping: Boolean = false

    override fun onConfigure(inputAudioFormat: AudioFormat): AudioFormat {
        val enc = inputAudioFormat.encoding
        if (enc != C.ENCODING_PCM_16BIT && enc != C.ENCODING_PCM_FLOAT) {
            throw UnhandledAudioFormatException(inputAudioFormat)
        }
        if (inputAudioFormat.channelCount < 1 || inputAudioFormat.sampleRate <= 0) {
            throw UnhandledAudioFormatException(inputAudioFormat)
        }
        channels = inputAudioFormat.channelCount
        sampleRate = inputAudioFormat.sampleRate
        isFloatEncoding = enc == C.ENCODING_PCM_FLOAT
        minGraceFrames = ((sampleRate.toLong() * 380L) / 1000L).toInt().coerceAtLeast(1024)
        silentFramesRun = 0
        skipping = false
        return inputAudioFormat
    }

    override fun queueInput(inputBuffer: ByteBuffer) {
        val remaining = inputBuffer.remaining()
        if (remaining == 0) return

        if (!gaplessEnabled) {
            val out = replaceOutputBuffer(remaining)
            out.put(inputBuffer)
            out.flip()
            return
        }

        val bytesPerSample = if (isFloatEncoding) 4 else 2
        val frameBytes = channels * bytesPerSample
        val frameCount = remaining / frameBytes
        if (frameCount <= 0) {
            val out = replaceOutputBuffer(remaining)
            out.put(inputBuffer)
            out.flip()
            return
        }

        val out = replaceOutputBuffer(remaining)
        val frameScratch = FloatArray(channels)
        for (i in 0 until frameCount) {
            var peak = 0f
            for (ch in 0 until channels) {
                val s = readSample(inputBuffer)
                frameScratch[ch] = s
                val a = abs(s)
                if (a > peak) peak = a
            }
            if (peak < SILENCE_THRESHOLD) {
                silentFramesRun++
                if (silentFramesRun > minGraceFrames) {
                    skipping = true
                    continue
                }
            } else {
                val resumed = skipping
                silentFramesRun = 0
                skipping = false
                if (resumed) {
                    for (ch in 0 until channels) {
                        writeSample(out, frameScratch[ch] * 0.5f)
                    }
                    continue
                }
            }
            for (ch in 0 until channels) {
                writeSample(out, frameScratch[ch])
            }
        }
        if (inputBuffer.hasRemaining()) {
            out.put(inputBuffer)
        }
        out.flip()
    }

    override fun onFlush() {
        silentFramesRun = 0
        skipping = false
    }

    override fun onReset() {
        silentFramesRun = 0
        skipping = false
    }

    private fun readSample(buf: ByteBuffer): Float {
        return if (isFloatEncoding) {
            buf.getFloat()
        } else {
            buf.getShort().toFloat() / 32768f
        }
    }

    private fun writeSample(buf: ByteBuffer, value: Float) {
        if (isFloatEncoding) {
            buf.putFloat(value)
        } else {
            val clamped = (value * 32767f).roundToInt().coerceIn(-32768, 32767).toShort()
            buf.putShort(clamped)
        }
    }

    companion object {
        private const val SILENCE_THRESHOLD = 0.0022f
    }
}
