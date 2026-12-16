package dev.rrs.studio

import android.content.Context
import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.Paint
import android.graphics.RectF
import android.util.AttributeSet
import android.view.View

/**
 * Draws the newest composited frame letterboxed into the view.
 */
class PreviewView(context: Context, attrs: AttributeSet? = null) : View(context, attrs) {
    private var bitmap: Bitmap? = null
    private val paint = Paint(Paint.FILTER_BITMAP_FLAG).apply { isAntiAlias = true }
    private val background = Paint().apply { color = Color.parseColor("#0B1020") }
    private val framePaint = Paint().apply {
        style = Paint.Style.STROKE
        strokeWidth = 2f
        color = Color.parseColor("#2A3350")
    }
    private val dst = RectF()

    fun setFrame(frame: Bitmap) {
        if (bitmap == null || bitmap!!.width != frame.width || bitmap!!.height != frame.height) {
            bitmap = frame
        } else {
            // Reuse the allocation to avoid per-frame GC pressure.
            val canvas = Canvas(bitmap!!)
            canvas.drawBitmap(frame, 0f, 0f, null)
        }
        invalidate()
    }

    override fun onDraw(canvas: Canvas) {
        canvas.drawRect(0f, 0f, width.toFloat(), height.toFloat(), background)
        val bmp = bitmap ?: return
        val scale = minOf(width.toFloat() / bmp.width, height.toFloat() / bmp.height)
        val w = bmp.width * scale
        val h = bmp.height * scale
        val left = (width - w) / 2f
        val top = (height - h) / 2f
        dst.set(left, top, left + w, top + h)
        canvas.drawBitmap(bmp, null, dst, paint)
        canvas.drawRect(dst, framePaint)
    }
}
