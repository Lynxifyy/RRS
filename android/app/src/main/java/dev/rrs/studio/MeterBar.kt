package dev.rrs.studio

import android.content.Context
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.Paint
import android.graphics.RectF
import android.util.AttributeSet
import android.view.View

/**
 * The audio mixer meter: an OBS-style bar that runs green → yellow → red and
 * remembers a slow-falling peak, driven by real dB values from the mixer.
 */
class MeterBar(context: Context, attrs: AttributeSet? = null) : View(context, attrs) {
    var level: Float = -60f
        set(value) {
            field = value
            peak = maxOf(peak - 0.6f, value)
            invalidate()
        }

    private var peak = -60f
    private val track = Paint().apply { color = Color.parseColor("#1B1D24") }
    private val fill = Paint().apply { isAntiAlias = true }
    private val peakPaint = Paint().apply { color = Color.parseColor("#E8EAF0") }
    private val bounds = RectF()

    private fun fraction(db: Float): Float = ((db + 60f) / 60f).coerceIn(0f, 1f)

    override fun onDraw(canvas: Canvas) {
        val h = height.toFloat()
        bounds.set(0f, 0f, width.toFloat(), h)
        canvas.drawRoundRect(bounds, 2f, 2f, track)
        val f = fraction(level)
        if (f > 0f) {
            fill.color = when {
                level > -6f -> Color.parseColor("#E85E75")
                level > -18f -> Color.parseColor("#EABC48")
                else -> Color.parseColor("#59D966")
            }
            canvas.drawRoundRect(0f, 0f, width * f, h, 2f, 2f, fill)
        }
        val p = fraction(peak)
        if (p > 0.02f) {
            val x = (width * p).coerceIn(0f, width - 2f)
            canvas.drawRect(x, 0f, x + 2f, h, peakPaint)
        }
    }
}
