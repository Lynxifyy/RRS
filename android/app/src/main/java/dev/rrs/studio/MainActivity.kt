package dev.rrs.studio

import android.graphics.Bitmap
import android.graphics.Color
import android.graphics.Typeface
import android.graphics.drawable.GradientDrawable
import android.os.Bundle
import android.util.Log
import android.os.SystemClock
import android.view.Gravity
import android.view.View
import android.view.ViewGroup
import android.view.WindowManager
import android.widget.AdapterView
import android.widget.ArrayAdapter
import android.widget.Button
import android.widget.FrameLayout
import android.widget.HorizontalScrollView
import android.widget.LinearLayout
import android.widget.ProgressBar
import android.widget.Spinner
import android.widget.TextView
import androidx.appcompat.app.AppCompatActivity
import androidx.core.view.ViewCompat
import androidx.core.view.WindowInsetsCompat
import org.json.JSONObject
import java.io.File
import java.nio.ByteBuffer
import java.text.SimpleDateFormat
import java.util.Date
import java.util.Locale
import java.util.concurrent.atomic.AtomicBoolean
import kotlin.concurrent.thread

/**
 * The Android studio: a live preview of the same `rrs-core` compositor the
 * desktop app and the CLI use, scene switching with a fade, MP4 recording
 * through MediaCodec and PNG snapshots.
 */
class MainActivity : AppCompatActivity() {

    private lateinit var preview: PreviewView
    private lateinit var sceneRow: LinearLayout
    private lateinit var status: TextView
    private lateinit var stats: TextView
    private lateinit var progress: ProgressBar
    private lateinit var recordButton: Button
    private lateinit var snapshotButton: Button
    private lateinit var transitionButton: Button
    private lateinit var qualitySpinner: Spinner
    private lateinit var outputSpinner: Spinner

    private var collectionJson: String = ""
    private var sceneNames: List<String> = emptyList()
    private var sceneButtons: MutableList<Button> = mutableListOf()
    private var currentScene: String = ""
    private var transitionFrom: String? = null
    private var transitionStartedAt = 0L
    private val transitionMs = 400L

    private val running = AtomicBoolean(true)
    private val recording = AtomicBoolean(false)
    private val startedAt = SystemClock.elapsedRealtime()

    private var previewWidth = 640
    private var previewHeight = 360
    private var previewBitmap: Bitmap? = null

    private var measuredFps = 0.0
    private var lastFrameMs = 0L
    private var lastOutput = ""

    private data class Preset(val label: String, val width: Int, val height: Int, val seconds: Int, val fps: Int)

    private val outputPresets = listOf(
        Preset("smoke 180p", 320, 180, 1, 10),
        Preset("360p · 3 s", 640, 360, 3, 15),
        Preset("540p · 5 s", 960, 540, 5, 30),
        Preset("720p · 10 s", 1280, 720, 10, 30),
        Preset("1080p · 15 s", 1920, 1080, 15, 30)
    )
    private var outputPreset = 1

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        window.addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
        collectionJson = Native.demoCollection()
        buildUi()
        loadScenes()
        startPreviewLoop()
    }

    override fun onDestroy() {
        running.set(false)
        super.onDestroy()
    }

    private fun elapsed(): Double = (SystemClock.elapsedRealtime() - startedAt) / 1000.0

    // ------------------------------------------------------------------- UI

    private fun buildUi() {
        val root = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setBackgroundColor(Color.parseColor("#0B1020"))
            setPadding(20, 16, 20, 12)
        }

        root.addView(buildHeader())

        val previewFrame = FrameLayout(this).apply {
            background = rounded(Color.parseColor("#151A2C"), 14f, Color.parseColor("#2A3350"))
            setPadding(6, 6, 6, 6)
        }
        preview = PreviewView(this)
        previewFrame.addView(
            preview,
            FrameLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT,
                ViewGroup.LayoutParams.MATCH_PARENT
            )
        )
        root.addView(
            previewFrame,
            LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, 0, 1f).apply {
                bottomMargin = 12
            }
        )

        root.addView(buildSceneRow())
        root.addView(buildControls())
        root.addView(buildFooter())
        // Android 15 draws edge to edge; keep the controls clear of the bars.
        ViewCompat.setOnApplyWindowInsetsListener(root) { view, insets ->
            val bars = insets.getInsets(WindowInsetsCompat.Type.systemBars())
            view.setPadding(dp(20) + bars.left, dp(16) + bars.top, dp(20) + bars.right, dp(12) + bars.bottom)
            insets
        }
        setContentView(root)
    }

    private fun buildHeader(): View {
        val bar = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
        }
        val title = TextView(this).apply {
            text = "RRS"
            setTextColor(Color.parseColor("#FF7A1A"))
            textSize = 26f
            typeface = Typeface.create("sans-serif", Typeface.BOLD)
        }
        val subtitle = TextView(this).apply {
            text = "  Rust Recording Studio"
            setTextColor(Color.parseColor("#96A0B4"))
            textSize = 15f
        }
        stats = TextView(this).apply {
            text = "v" + Native.version()
            setTextColor(Color.parseColor("#96A0B4"))
            textSize = 12f
            gravity = Gravity.END
            typeface = Typeface.MONOSPACE
        }
        bar.addView(title)
        bar.addView(subtitle)
        bar.addView(stats, LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f))
        return bar
    }

    private fun buildSceneRow(): View {
        val scroll = HorizontalScrollView(this).apply {
            isHorizontalScrollBarEnabled = false
        }
        sceneRow = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            setPadding(0, 4, 0, 8)
        }
        scroll.addView(sceneRow)
        return scroll
    }

    private fun buildControls(): View {
        val row = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
        }

        recordButton = Button(this).apply {
            text = getString(R.string.record)
            setTextColor(Color.WHITE)
            textSize = 13f
            background = rounded(Color.parseColor("#2E7D4F"), 10f)
            setOnClickListener { toggleRecording() }
        }
        snapshotButton = Button(this).apply {
            text = getString(R.string.snapshot)
            setTextColor(Color.parseColor("#E6EAF5"))
            textSize = 13f
            background = rounded(Color.parseColor("#1E2438"), 10f)
            setOnClickListener { takeSnapshot() }
        }
        transitionButton = Button(this).apply {
            text = getString(R.string.transition)
            setTextColor(Color.parseColor("#E6EAF5"))
            textSize = 13f
            background = rounded(Color.parseColor("#1E2438"), 10f)
            setOnClickListener { cycleScene() }
        }

        qualitySpinner = Spinner(this).apply {
            adapter = ArrayAdapter(
                this@MainActivity,
                android.R.layout.simple_spinner_dropdown_item,
                listOf("preview 360p", "preview 720p", "preview 1080p")
            )
            setSelection(0)
            onItemSelectedListener = object : AdapterView.OnItemSelectedListener {
                override fun onItemSelected(p: AdapterView<*>?, v: View?, pos: Int, id: Long) {
                    val sizes = listOf(640 to 360, 1280 to 720, 1920 to 1080)
                    previewWidth = sizes[pos].first
                    previewHeight = sizes[pos].second
                    previewBitmap = null
                }
                override fun onNothingSelected(p: AdapterView<*>?) {}
            }
        }

        outputSpinner = Spinner(this).apply {
            adapter = ArrayAdapter(
                this@MainActivity,
                android.R.layout.simple_spinner_dropdown_item,
                outputPresets.map { it.label }
            )
            setSelection(outputPreset)
            onItemSelectedListener = object : AdapterView.OnItemSelectedListener {
                override fun onItemSelected(p: AdapterView<*>?, v: View?, pos: Int, id: Long) {
                    outputPreset = pos
                }
                override fun onNothingSelected(p: AdapterView<*>?) {}
            }
        }

        row.addView(recordButton, LinearLayout.LayoutParams(dp(120), dp(44)))
        row.addView(snapshotButton, LinearLayout.LayoutParams(dp(120), dp(44)).apply { marginStart = dp(8) })
        row.addView(transitionButton, LinearLayout.LayoutParams(dp(130), dp(44)).apply { marginStart = dp(8) })
        row.addView(View(this), LinearLayout.LayoutParams(0, 1, 1f))
        row.addView(qualitySpinner, LinearLayout.LayoutParams(dp(150), dp(44)))
        row.addView(outputSpinner, LinearLayout.LayoutParams(dp(130), dp(44)).apply { marginStart = dp(8) })
        return row
    }

    private fun buildFooter(): View {
        val column = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setPadding(0, 8, 0, 0)
        }
        progress = ProgressBar(this, null, android.R.attr.progressBarStyleHorizontal).apply {
            max = 100
            progress = 0
            visibility = View.INVISIBLE
        }
        status = TextView(this).apply {
            text = "Ready"
            setTextColor(Color.parseColor("#96A0B4"))
            textSize = 12f
            typeface = Typeface.MONOSPACE
            setPadding(0, 4, 0, 0)
        }
        column.addView(progress, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, dp(4)))
        column.addView(status)
        return column
    }

    private fun rounded(fill: Int, radius: Float, stroke: Int? = null): GradientDrawable {
        return GradientDrawable().apply {
            shape = GradientDrawable.RECTANGLE
            setColor(fill)
            cornerRadius = radius * resources.displayMetrics.density
            if (stroke != null) setStroke(2, stroke)
        }
    }

    private fun dp(value: Int): Int = (value * resources.displayMetrics.density).toInt()

    // --------------------------------------------------------------- scenes

    private fun loadScenes() {
        try {
            val info = JSONObject(Native.scenes(collectionJson))
            val scenes = info.getJSONArray("scenes")
            sceneNames = (0 until scenes.length()).map { scenes.getJSONObject(it).getString("name") }
            currentScene = sceneNames.firstOrNull() ?: "Studio"
            sceneRow.removeAllViews()
            sceneButtons = mutableListOf()
            for (name in sceneNames) {
                val button = Button(this).apply {
                    text = name
                    textSize = 12f
                    setTextColor(Color.parseColor("#E6EAF5"))
                    background = rounded(Color.parseColor("#1E2438"), 10f)
                    setOnClickListener { switchScene(name) }
                }
                sceneRow.addView(button, LinearLayout.LayoutParams(dp(150), dp(38)).apply { marginEnd = dp(8) })
                sceneButtons.add(button)
            }
            highlightScene()
            val problems = info.getJSONArray("problems")
            if (problems.length() > 0) {
                status.text = "collection: ${problems.length()} problem(s)"
            } else {
                status.text = "collection loaded · ${sceneNames.size} scenes"
            }
        } catch (e: Throwable) {
            status.text = "cannot load collection: ${e.message}"
        }
    }

    private fun highlightScene() {
        sceneNames.forEachIndexed { index, name ->
            val selected = name == currentScene
            sceneButtons.getOrNull(index)?.apply {
                background = rounded(
                    Color.parseColor(if (selected) "#2C3556" else "#1E2438"),
                    10f,
                    if (selected) Color.parseColor("#FF7A1A") else null
                )
            }
        }
    }

    private fun switchScene(name: String) {
        if (name == currentScene) return
        transitionFrom = currentScene
        transitionStartedAt = SystemClock.elapsedRealtime()
        currentScene = name
        highlightScene()
    }

    private fun cycleScene() {
        if (sceneNames.isEmpty()) return
        val index = (sceneNames.indexOf(currentScene) + 1) % sceneNames.size
        switchScene(sceneNames[index])
    }

    // -------------------------------------------------------------- preview

    private fun startPreviewLoop() {
        thread(name = "rrs-preview", isDaemon = true) {
            var frames = 0
            var windowStart = SystemClock.elapsedRealtime()
            while (running.get()) {
                val frameStart = SystemClock.elapsedRealtime()
                val w = previewWidth
                val h = previewHeight
                val scene = currentScene
                val from = transitionFrom
                val t = elapsed()
                val bytes = try {
                    if (from != null) {
                        val progress = (SystemClock.elapsedRealtime() - transitionStartedAt) / transitionMs.toDouble()
                        if (progress >= 1.0) {
                            transitionFrom = null
                            Native.renderRgba(collectionJson, scene, t, w, h)
                        } else {
                            Native.renderTransition(collectionJson, from, scene, progress, t, w, h)
                        }
                    } else {
                        Native.renderRgba(collectionJson, scene, t, w, h)
                    }
                } catch (e: Throwable) {
                    runOnUiThread { status.text = "render error: ${e.message}" }
                    null
                }
                val nativeMs = SystemClock.elapsedRealtime() - frameStart
                if (bytes != null && bytes.size == w * h * 4) {
                    val bitmap = previewBitmap?.takeIf { it.width == w && it.height == h }
                        ?: Bitmap.createBitmap(w, h, Bitmap.Config.ARGB_8888).also { previewBitmap = it }
                    bitmap.copyPixelsFromBuffer(ByteBuffer.wrap(bytes))
                    preview.post { preview.setFrame(bitmap) }
                }
                frames++
                val now = SystemClock.elapsedRealtime()
                lastFrameMs = now - frameStart
                if (frames % 5 == 0) {
                    Log.d("RRS", "frame ${w}x$h native=$nativeMs total=$lastFrameMs ms")
                }
                if (now - windowStart >= 1000) {
                    measuredFps = frames * 1000.0 / (now - windowStart)
                    frames = 0
                    windowStart = now
                    updateStats()
                }
                val budget = 66 - lastFrameMs
                if (budget > 0) Thread.sleep(budget)
            }
        }
    }

    private fun updateStats() {
        runOnUiThread {
            stats.text = String.format(
                Locale.US,
                "v%s · %.1f fps · %d ms · %dx%d",
                Native.version(),
                measuredFps,
                lastFrameMs,
                previewWidth,
                previewHeight
            )
        }
    }

    // ------------------------------------------------------------ recording

    private fun toggleRecording() {
        if (recording.get()) {
            recording.set(false)
            recordButton.text = getString(R.string.record)
            status.text = "stopping…"
            return
        }
        val preset = outputPresets[outputPreset]
        val (width, height, seconds, fps) = listOf(preset.width, preset.height, preset.seconds, preset.fps)
        val name = "RRS-" + SimpleDateFormat("yyyyMMdd-HHmmss", Locale.US).format(Date()) + ".mp4"
        val dir = getExternalFilesDir(null) ?: filesDir
        val file = File(dir, name)
        val scene = currentScene
        val json = collectionJson
        recording.set(true)
        recordButton.text = getString(R.string.stop)
        progress.visibility = View.VISIBLE
        progress.progress = 0

        thread(name = "rrs-record") {
            var recorder: Mp4Recorder? = null
            try {
                recorder = Mp4Recorder(file.absolutePath, width, height, fps, 6_000_000)
                val total = seconds * fps
                for (i in 0 until total) {
                    if (!recording.get()) break
                    val frame = Native.renderI420(json, scene, i.toDouble() / fps, width, height)
                    if (frame != null) recorder.encode(frame)
                    if (i % 3 == 0) {
                        val percent = (i * 100) / total
                        runOnUiThread {
                            progress.progress = percent
                            status.text = "recording $scene · $width×$height · frame $i/$total"
                        }
                    }
                }
                recorder.finish()
                lastOutput = file.absolutePath
                runOnUiThread {
                    status.text = "saved ${file.name} · ${file.length() / 1024} KiB · $scene"
                    progress.progress = 100
                }
            } catch (e: Throwable) {
                runOnUiThread { status.text = "recording failed: ${e.message}" }
                try {
                    recorder?.finish()
                } catch (_: Throwable) {
                }
            } finally {
                recording.set(false)
                runOnUiThread {
                    recordButton.text = getString(R.string.record)
                    progress.visibility = View.INVISIBLE
                }
            }
        }
    }

    private fun takeSnapshot() {
        val preset = outputPresets[outputPreset]
        val width = preset.width
        val height = preset.height
        val name = "RRS-" + SimpleDateFormat("yyyyMMdd-HHmmss", Locale.US).format(Date()) + ".png"
        val dir = getExternalFilesDir(null) ?: filesDir
        val file = File(dir, name)
        val scene = currentScene
        val json = collectionJson
        val t = elapsed()
        thread(name = "rrs-snapshot") {
            val ok = try {
                Native.savePng(json, scene, t, width, height, file.absolutePath)
            } catch (e: Throwable) {
                false
            }
            lastOutput = file.absolutePath
            runOnUiThread {
                status.text = if (ok) {
                    "snapshot saved · ${file.name} · $width×$height"
                } else {
                    "snapshot failed"
                }
            }
        }
    }
}
