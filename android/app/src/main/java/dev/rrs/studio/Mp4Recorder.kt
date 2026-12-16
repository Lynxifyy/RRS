package dev.rrs.studio

import android.media.Image
import android.media.MediaCodec
import android.media.MediaCodecInfo
import android.media.MediaFormat
import android.media.MediaMuxer
import java.io.File

/**
 * H.264 recording through MediaCodec, muxed by MediaMuxer.
 *
 * The compositor hands over planar I420 frames; this class copies them into the
 * codec's input image (respecting the codec's row and pixel strides) and writes
 * the encoded access units to an MP4 file.
 */
class Mp4Recorder(
    path: String,
    private val width: Int,
    private val height: Int,
    fps: Int,
    bitrate: Int
) {
    private val codec: MediaCodec = MediaCodec.createEncoderByType(MediaFormat.MIMETYPE_VIDEO_AVC)
    private val muxer = MediaMuxer(path, MediaMuxer.OutputFormat.MUXER_OUTPUT_MPEG_4)
    private val bufferInfo = MediaCodec.BufferInfo()
    private val frameDurationUs = 1_000_000L / fps
    private var trackIndex = -1
    private var muxerStarted = false
    private var frames = 0
    private val frameSize = width * height * 3 / 2
    val output = File(path)

    init {
        val format = MediaFormat.createVideoFormat(MediaFormat.MIMETYPE_VIDEO_AVC, width, height)
        format.setInteger(
            MediaFormat.KEY_COLOR_FORMAT,
            MediaCodecInfo.CodecCapabilities.COLOR_FormatYUV420Flexible
        )
        format.setInteger(MediaFormat.KEY_BIT_RATE, bitrate)
        format.setInteger(MediaFormat.KEY_FRAME_RATE, fps)
        format.setInteger(MediaFormat.KEY_I_FRAME_INTERVAL, 2)
        format.setInteger(MediaFormat.KEY_MAX_INPUT_SIZE, frameSize)
        codec.configure(format, null, null, MediaCodec.CONFIGURE_FLAG_ENCODE)
        codec.start()
    }

    fun encode(i420: ByteArray): Boolean {
        if (i420.size < frameSize) return false
        var index = -1
        var attempts = 0
        while (index < 0 && attempts < 10) {
            index = codec.dequeueInputBuffer(20_000)
            if (index < 0) drain(false)
            attempts++
        }
        if (index < 0) return false
        val image = codec.getInputImage(index)
        if (image != null) {
            val ySize = width * height
            val chromaSize = ySize / 4
            copyPlane(image.planes[0], i420, 0, width, height)
            copyPlane(image.planes[1], i420, ySize, width / 2, height / 2)
            copyPlane(image.planes[2], i420, ySize + chromaSize, width / 2, height / 2)
        }
        val pts = frames * frameDurationUs
        codec.queueInputBuffer(index, 0, frameSize, pts, 0)
        frames++
        drain(false)
        return true
    }

    private fun copyPlane(plane: Image.Plane, src: ByteArray, offset: Int, w: Int, h: Int) {
        val buffer = plane.buffer
        val rowStride = plane.rowStride
        val pixelStride = plane.pixelStride
        var srcPos = offset
        for (row in 0 until h) {
            val base = row * rowStride
            var col = 0
            while (col < w) {
                val at = base + col * pixelStride
                if (at < buffer.limit()) {
                    buffer.put(at, src[srcPos + col])
                }
                col++
            }
            srcPos += w
        }
    }

    private fun drain(endOfStream: Boolean) {
        val timeout = if (endOfStream) 10_000L else 0L
        while (true) {
            val index = codec.dequeueOutputBuffer(bufferInfo, timeout)
            when {
                index == MediaCodec.INFO_TRY_AGAIN_LATER -> return
                index == MediaCodec.INFO_OUTPUT_FORMAT_CHANGED -> {
                    if (!muxerStarted) {
                        trackIndex = muxer.addTrack(codec.outputFormat)
                        muxer.start()
                        muxerStarted = true
                    }
                }
                index >= 0 -> {
                    val buffer = codec.getOutputBuffer(index)
                    if (bufferInfo.flags and MediaCodec.BUFFER_FLAG_CODEC_CONFIG != 0) {
                        bufferInfo.size = 0
                    }
                    if (bufferInfo.size > 0 && muxerStarted && buffer != null) {
                        buffer.position(bufferInfo.offset)
                        buffer.limit(bufferInfo.offset + bufferInfo.size)
                        muxer.writeSampleData(trackIndex, buffer, bufferInfo)
                    }
                    codec.releaseOutputBuffer(index, false)
                    if (bufferInfo.flags and MediaCodec.BUFFER_FLAG_END_OF_STREAM != 0) return
                }
            }
        }
    }

    fun finish() {
        val index = codec.dequeueInputBuffer(20_000)
        if (index >= 0) {
            codec.queueInputBuffer(
                index,
                0,
                0,
                frames * frameDurationUs,
                MediaCodec.BUFFER_FLAG_END_OF_STREAM
            )
        }
        drain(true)
        codec.stop()
        codec.release()
        if (muxerStarted) {
            muxer.stop()
            muxerStarted = false
        }
        muxer.release()
    }

    fun frameCount(): Int = frames
}
