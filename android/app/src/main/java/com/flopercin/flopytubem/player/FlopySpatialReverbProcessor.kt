package com.flopercin.flopytubem.player

import androidx.media3.common.C
import androidx.media3.common.audio.AudioProcessor.AudioFormat
import androidx.media3.common.audio.AudioProcessor.UnhandledAudioFormatException
import androidx.media3.common.audio.BaseAudioProcessor
import androidx.media3.common.util.UnstableApi
import java.nio.ByteBuffer
import kotlin.math.abs
import kotlin.math.roundToInt
import kotlin.math.tanh

@UnstableApi
class FlopySpatialReverbProcessor : BaseAudioProcessor() {

    @Volatile
    private var enabled: Boolean = false

    @Volatile
    private var reverbAmount: Float = 0f

    @Volatile
    private var spatialWidth: Float = 0f

    private var channels: Int = 2
    private var sampleRate: Float = 48_000f
    private var isFloatEncoding: Boolean = false
    private var channelReverbs: Array<ChannelReverb> = emptyArray()

    fun update(enabled: Boolean, reverbAmount: Float, spatialWidth: Float) {
        this.enabled = enabled
        this.reverbAmount = reverbAmount.coerceIn(0f, 1f)
        this.spatialWidth = spatialWidth.coerceIn(0f, 1f)
    }

    override fun onConfigure(inputAudioFormat: AudioFormat): AudioFormat {
        val enc = inputAudioFormat.encoding
        if (enc != C.ENCODING_PCM_16BIT && enc != C.ENCODING_PCM_FLOAT) {
            throw UnhandledAudioFormatException(inputAudioFormat)
        }
        if (inputAudioFormat.channelCount < 1 || inputAudioFormat.sampleRate <= 0) {
            throw UnhandledAudioFormatException(inputAudioFormat)
        }
        channels = inputAudioFormat.channelCount
        sampleRate = inputAudioFormat.sampleRate.toFloat()
        isFloatEncoding = enc == C.ENCODING_PCM_FLOAT
        channelReverbs = Array(channels) { ch ->
            ChannelReverb(sampleRate, if (ch % 2 == 1) 23 else 0)
        }
        return inputAudioFormat
    }

    override fun queueInput(inputBuffer: ByteBuffer) {
        val remaining = inputBuffer.remaining()
        if (remaining == 0) return

        val rev = reverbAmount
        val spat = spatialWidth
        if (!enabled || (rev <= 0.01f && spat <= 0.01f)) {
            val out = replaceOutputBuffer(remaining)
            out.put(inputBuffer)
            out.flip()
            return
        }

        val out = replaceOutputBuffer(remaining)
        val bytesPerSample = if (isFloatEncoding) 4 else 2
        val frameBytes = channels * bytesPerSample
        val frameCount = remaining / frameBytes
        if (frameCount <= 0) {
            out.put(inputBuffer)
            out.flip()
            return
        }

        val wet = rev * 0.36f
        val dry = 1f - rev * 0.14f
        val midGain = 1f - spat * 0.10f
        val sideGain = 1f + spat * 0.90f

        if (channels == 2) {
            val revL = channelReverbs[0]
            val revR = channelReverbs[1]
            for (i in 0 until frameCount) {
                var l = readSample(inputBuffer)
                var r = readSample(inputBuffer)
                if (spat > 0.01f) {
                    val mid = 0.5f * (l + r) * midGain
                    val side = 0.5f * (l - r) * sideGain
                    l = mid + side
                    r = mid - side
                }
                if (rev > 0.01f) {
                    val rl = revL.process(l)
                    val rr = revR.process(r)
                    l = dry * l + wet * (rl * 0.85f + rr * 0.15f)
                    r = dry * r + wet * (rr * 0.85f + rl * 0.15f)
                }
                writeSample(out, softLimit(l))
                writeSample(out, softLimit(r))
            }
        } else {
            for (i in 0 until frameCount) {
                for (ch in 0 until channels) {
                    var s = readSample(inputBuffer)
                    if (rev > 0.01f && ch < channelReverbs.size) {
                        val rOut = channelReverbs[ch].process(s)
                        s = dry * s + wet * rOut
                    }
                    writeSample(out, softLimit(s))
                }
            }
        }

        if (inputBuffer.hasRemaining()) {
            out.put(inputBuffer)
        }
        out.flip()
    }

    override fun onFlush() {
        for (rev in channelReverbs) {
            rev.clear()
        }
    }

    override fun onReset() {
        channelReverbs = emptyArray()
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

    private fun softLimit(x: Float): Float {
        val ax = abs(x)
        if (ax <= 0.88f) return x
        val sign = if (x >= 0f) 1f else -1f
        return (sign * (0.88f + tanh((ax - 0.88f).toDouble()).toFloat() * 0.12f)).coerceIn(-1f, 1f)
    }

    private class CombFilter(size: Int) {
        private val buf = FloatArray(size.coerceAtLeast(8))
        private var idx = 0
        private var filterStore = 0f

        fun process(input: Float): Float {
            val out = buf[idx]
            filterStore = out * 0.68f + filterStore * 0.32f
            buf[idx] = input + filterStore * 0.78f
            idx++
            if (idx >= buf.size) idx = 0
            return out
        }

        fun clear() {
            buf.fill(0f)
            idx = 0
            filterStore = 0f
        }
    }

    private class AllpassFilter(size: Int) {
        private val buf = FloatArray(size.coerceAtLeast(8))
        private var idx = 0

        fun process(input: Float): Float {
            val bufOut = buf[idx]
            val out = -input + bufOut
            buf[idx] = input + bufOut * 0.5f
            idx++
            if (idx >= buf.size) idx = 0
            return out
        }

        fun clear() {
            buf.fill(0f)
            idx = 0
        }
    }

    private class ChannelReverb(sampleRate: Float, private val stereoSpread: Int) {
        private val scale = (sampleRate / 44_100f).coerceIn(0.5f, 4f)
        private fun scaled(base: Int) = ((base + stereoSpread) * scale).roundToInt()

        private val combs = arrayOf(
            CombFilter(scaled(1557)),
            CombFilter(scaled(1617)),
            CombFilter(scaled(1491)),
            CombFilter(scaled(1422)),
        )
        private val allpasses = arrayOf(
            AllpassFilter(scaled(556)),
            AllpassFilter(scaled(441)),
        )

        fun process(input: Float): Float {
            val scaledIn = input * 0.22f
            var acc = 0f
            for (c in combs) {
                acc += c.process(scaledIn)
            }
            for (a in allpasses) {
                acc = a.process(acc)
            }
            return acc
        }

        fun clear() {
            for (c in combs) c.clear()
            for (a in allpasses) a.clear()
        }
    }
}
