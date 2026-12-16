package dev.rrs.studio

import android.graphics.Bitmap
import android.graphics.Color
import android.graphics.Typeface
import android.graphics.drawable.GradientDrawable
import android.os.Bundle
import android.os.Process
import android.os.SystemClock
import android.view.Gravity
import android.view.View
import android.view.ViewGroup
import android.view.WindowManager
import android.widget.AdapterView
import android.widget.ArrayAdapter
import android.widget.FrameLayout
import android.widget.LinearLayout
import android.widget.ProgressBar
import android.widget.ScrollView
import android.widget.Spinner
import android.widget.TextView
import androidx.appcompat.app.AlertDialog
import androidx.appcompat.app.AppCompatActivity
import androidx.core.view.ViewCompat
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import org.json.JSONArray
import org.json.JSONObject
import java.io.File
import java.nio.ByteBuffer
import java.text.SimpleDateFormat
import java.util.Date
import java.util.Locale
import java.util.concurrent.atomic.AtomicBoolean
import kotlin.concurrent.thread

/**
 * The Android studio: the same OBS-style layout as the desktop app, driven by
 * the same `rrs-core` compositor. Scenes and sources sit in a left dock, the
 * program (or the preview, in studio mode) fills the centre, the audio mixer
 * and the transition controls run underneath, and the output buttons live in
 * the right dock.
 */
class MainActivity : AppCompatActivity() {

    private data class ItemInfo(
        val source: String,
        val name: String,
        val kind: String,
        val audio: Boolean,
        val visible: Boolean,
        val locked: Boolean
    )

    private data class SceneInfo(val name: String, val items: List<ItemInfo>)

    private data class AudioInfo(val id: String, val name: String, val volumeDb: Float, val muted: Boolean)

    private data class Preset(val label: String, val width: Int, val height: Int, val seconds: Int, val fps: Int)

    private lateinit var preview: PreviewView
    private lateinit var previewLabel: TextView
    private lateinit var program: PreviewView
    private lateinit var programLabel: TextView
    private lateinit var programFrame: View
    private lateinit var scenesList: LinearLayout
    private lateinit var sourcesList: LinearLayout
    private lateinit var mixerList: LinearLayout
    private lateinit var status: TextView
    private lateinit var recBadge: TextView
    private lateinit var stats: TextView
    private lateinit var progress: ProgressBar
    private lateinit var recordButton: TextView
    private lateinit var studioButton: TextView
    private lateinit var sourceName: TextView
    private lateinit var durationSpinner: Spinner
    private lateinit var outputSpinner: Spinner
    private lateinit var previewSpinner: Spinner

    private var collectionJson = ""
    private var scenes: List<SceneInfo> = emptyList()
    private var audio: List<AudioInfo> = emptyList()
    private var selectedScene = 0
    private var liveScene = 0
    private var selectedSource: String? = null
    private var studioMode = false

    private var transitionFrom: String? = null
    private var transitionStartedAt = 0L
    private var transitionMs = 500L

    private val running = AtomicBoolean(true)
    private val recording = AtomicBoolean(false)
    private val startedAt = SystemClock.elapsedRealtime()

    private var previewWidth = 480
    private var previewHeight = 270
    private var previewBitmap: Bitmap? = null
    private var programBitmap: Bitmap? = null

    private var measuredFps = 0.0
    private var lastFrameMs = 0L
    private var lastOutput = ""
    private var recordStartedAt = 0L

    private val outputPresets = listOf(
        Preset("smoke 180p", 320, 180, 1, 10),
        Preset("360p · 3 s", 640, 360, 3, 15),
        Preset("540p · 5 s", 960, 540, 5, 30),
        Preset("720p · 10 s", 1280, 720, 10, 30),
        Preset("1080p · 15 s", 1920, 1080, 15, 30)
    )
    private var outputPreset = 3

    private val bgWindow = Color.parseColor("#1D1F26")
    private val bgBase = Color.parseColor("#272A33")
    private val bgPreview = Color.parseColor("#13141A")
    private val bgDock = Color.parseColor("#23262E")
    private val bgHeader = Color.parseColor("#323540")
    private val bgInput = Color.parseColor("#2C2F39")
    private val grey4 = Color.parseColor("#3C404D")
    private val primary = Color.parseColor("#284CB8")
    private val textColor = Color.WHITE
    private val muted = Color.parseColor("#969696")
    private val red = Color.parseColor("#E85E75")
    private val green = Color.parseColor("#59D966")

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        window.addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
        collectionJson = Native.demoCollection()
        buildUi()
        loadScenes()
        startPreviewLoop()
        startMeterLoop()
    }

    override fun onDestroy() {
        running.set(false)
        super.onDestroy()
    }

    private fun elapsed(): Double = (SystemClock.elapsedRealtime() - startedAt) / 1000.0

    // ------------------------------------------------------------------ theme

    private fun rounded(fill: Int, radius: Float, stroke: Int? = null): GradientDrawable {
        return GradientDrawable().apply {
            shape = GradientDrawable.RECTANGLE
            setColor(fill)
            cornerRadius = radius * resources.displayMetrics.density
            if (stroke != null) setStroke(1, stroke)
        }
    }

    private fun dp(value: Int): Int = (value * resources.displayMetrics.density).toInt()

    private fun label(text: String, size: Float = 12f, tint: Int = textColor, bold: Boolean = false): TextView {
        return TextView(this).apply {
            this.text = text
            setTextColor(tint)
            textSize = size
            if (bold) typeface = Typeface.create("sans-serif-medium", Typeface.BOLD)
            gravity = Gravity.CENTER_VERTICAL
        }
    }

    private fun dockHeader(title: String): View {
        val row = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            setBackgroundColor(bgHeader)
            setPadding(dp(8), 0, dp(8), 0)
        }
        row.addView(label(title, 12f, textColor, bold = true), LinearLayout.LayoutParams(0, dp(26), 1f))
        return row
    }

    private fun space(height: Int): View = View(this).apply {
        layoutParams = LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, dp(height))
    }

    private fun controlButton(title: String, onClick: () -> Unit): TextView {
        return label(title, 12f, textColor).apply {
            gravity = Gravity.CENTER
            background = rounded(bgInput, 3f, grey4)
            setOnClickListener { onClick() }
        }
    }

    // --------------------------------------------------------------------- UI

    private fun buildUi() {
        val root = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setBackgroundColor(bgWindow)
        }
        root.addView(buildTopBar())

        val body = LinearLayout(this).apply { orientation = LinearLayout.HORIZONTAL }
        body.addView(buildLeftDock(), LinearLayout.LayoutParams(dp(226), ViewGroup.LayoutParams.MATCH_PARENT))
        body.addView(buildCentre(), LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.MATCH_PARENT, 1f))
        body.addView(buildRightDock(), LinearLayout.LayoutParams(dp(196), ViewGroup.LayoutParams.MATCH_PARENT))
        root.addView(body, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, 0, 1f))
        root.addView(buildStatusBar())

        WindowCompat.setDecorFitsSystemWindows(window, false)
        ViewCompat.setOnApplyWindowInsetsListener(root) { view, insets ->
            val bars = insets.getInsets(
                WindowInsetsCompat.Type.systemBars() or WindowInsetsCompat.Type.displayCutout()
            )
            view.setPadding(bars.left, bars.top, bars.right, bars.bottom)
            WindowInsetsCompat.CONSUMED
        }
        setContentView(root)
    }

    private fun buildTopBar(): View {
        val bar = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            setBackgroundColor(bgHeader)
            setPadding(dp(12), 0, dp(12), 0)
        }
        bar.addView(label("RRS Studio", 15f, textColor, bold = true))
        bar.addView(
            label("   Rust Recording Studio", 11f, muted),
            LinearLayout.LayoutParams(ViewGroup.LayoutParams.WRAP_CONTENT, dp(34))
        )
        bar.addView(View(this), LinearLayout.LayoutParams(0, 1, 1f))
        bar.addView(label("Profile: RRS Demo", 11f, muted))
        bar.addView(
            label("   v" + Native.version(), 10f, muted).apply { typeface = Typeface.MONOSPACE },
            LinearLayout.LayoutParams(ViewGroup.LayoutParams.WRAP_CONTENT, dp(34))
        )
        return bar
    }

    private fun buildLeftDock(): View {
        val column = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setBackgroundColor(bgDock)
        }
        column.addView(dockHeader("Scenes"))
        val sceneScroll = ScrollView(this).apply {
            isVerticalScrollBarEnabled = true
            setBackgroundColor(bgBase)
        }
        scenesList = LinearLayout(this).apply { orientation = LinearLayout.VERTICAL }
        sceneScroll.addView(scenesList)
        column.addView(sceneScroll, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, 0, 1f))

        column.addView(dockHeader("Sources"))
        val sourceScroll = ScrollView(this).apply {
            isVerticalScrollBarEnabled = true
            setBackgroundColor(bgBase)
        }
        sourcesList = LinearLayout(this).apply { orientation = LinearLayout.VERTICAL }
        sourceScroll.addView(sourcesList)
        column.addView(sourceScroll, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, 0, 1.2f))
        return column
    }

    private fun buildCentre(): View {
        val column = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setBackgroundColor(bgWindow)
            setPadding(dp(6), dp(6), dp(6), dp(6))
        }

        val row = LinearLayout(this).apply { orientation = LinearLayout.HORIZONTAL }
        preview = PreviewView(this)
        program = PreviewView(this)
        val previewFrame = pane("Program", preview, isProgram = false)
        programFrame = pane("Program", program, isProgram = true)
        row.addView(previewFrame, LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.MATCH_PARENT, 1f))
        row.addView(programFrame, LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.MATCH_PARENT, 1f))
        programFrame.visibility = View.GONE
        column.addView(row, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, 0, 1f))

        column.addView(buildSourceToolbar())
        column.addView(buildMixer(), LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, dp(92)))
        return column
    }

    private fun pane(title: String, view: PreviewView, isProgram: Boolean): View {
        val frame = FrameLayout(this).apply {
            background = rounded(bgPreview, 3f, grey4)
            setPadding(dp(2), dp(2), dp(2), dp(2))
        }
        frame.addView(
            view,
            FrameLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT)
        )
        val label = label(title, 10f, muted).apply {
            setPadding(dp(8), dp(4), dp(8), dp(4))
            background = rounded(Color.parseColor("#9913141A"), 3f)
        }
        if (isProgram) programLabel = label else previewLabel = label
        frame.addView(
            label,
            FrameLayout.LayoutParams(ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT).apply {
                gravity = Gravity.TOP or Gravity.START
                setMargins(dp(6), dp(6), 0, 0)
            }
        )
        return frame
    }

    private fun buildSourceToolbar(): View {
        val row = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            setBackgroundColor(bgBase)
            setPadding(dp(8), 0, dp(4), 0)
        }
        sourceName = label("No source selected", 11f, textColor)
        row.addView(sourceName, LinearLayout.LayoutParams(0, dp(28), 1f))
        for (title in listOf("Transform", "Properties", "Filters")) {
            val button = label(title, 11f, textColor).apply {
                gravity = Gravity.CENTER
                setPadding(dp(10), 0, dp(10), 0)
                background = rounded(bgInput, 3f, grey4)
                setOnClickListener { showSourceDialog(title) }
            }
            row.addView(
                button,
                LinearLayout.LayoutParams(ViewGroup.LayoutParams.WRAP_CONTENT, dp(22)).apply { marginStart = dp(4) }
            )
        }
        return row
    }

    private fun buildMixer(): View {
        val column = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setBackgroundColor(bgDock)
        }
        column.addView(dockHeader("Audio Mixer"))
        mixerList = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setBackgroundColor(bgBase)
        }
        column.addView(mixerList, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, 0, 1f))
        return column
    }

    private fun buildRightDock(): View {
        val column = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setBackgroundColor(bgDock)
            setPadding(dp(6), dp(6), dp(6), dp(6))
        }

        column.addView(dockHeader("Scene Transitions"))
        val transitionSpinner = Spinner(this).apply {
            adapter = ArrayAdapter(
                this@MainActivity,
                android.R.layout.simple_spinner_dropdown_item,
                listOf("Fade", "Cut")
            )
            setSelection(0)
        }
        column.addView(transitionSpinner, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, dp(38)))
        durationSpinner = Spinner(this).apply {
            adapter = ArrayAdapter(
                this@MainActivity,
                android.R.layout.simple_spinner_dropdown_item,
                listOf("200 ms", "500 ms", "1000 ms")
            )
            setSelection(1)
            onItemSelectedListener = object : AdapterView.OnItemSelectedListener {
                override fun onItemSelected(p: AdapterView<*>?, v: View?, pos: Int, id: Long) {
                    transitionMs = listOf(200L, 500L, 1000L)[pos]
                }

                override fun onNothingSelected(p: AdapterView<*>?) {}
            }
        }
        column.addView(
            durationSpinner,
            LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, dp(38)).apply { topMargin = dp(4) }
        )

        column.addView(space(10))
        column.addView(dockHeader("Controls"))
        recordButton = controlButton("Start Recording") { toggleRecording() }
        column.addView(recordButton, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, dp(40)))
        column.addView(
            controlButton("Transition") { runTransition() },
            LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, dp(36)).apply { topMargin = dp(4) }
        )
        studioButton = controlButton("Studio Mode") { toggleStudioMode() }
        column.addView(
            studioButton,
            LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, dp(36)).apply { topMargin = dp(4) }
        )
        column.addView(
            controlButton("Snapshot") { takeSnapshot() },
            LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, dp(36)).apply { topMargin = dp(4) }
        )

        column.addView(space(10))
        column.addView(dockHeader("Diagnostics"))
        column.addView(
            controlButton("Render benchmark") { showBenchmark() },
            LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, dp(36))
        )

        column.addView(space(10))
        column.addView(dockHeader("Output"))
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
        column.addView(outputSpinner, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, dp(38)))

        column.addView(space(10))
        column.addView(dockHeader("Preview"))
        previewSpinner = Spinner(this).apply {
            adapter = ArrayAdapter(
                this@MainActivity,
                android.R.layout.simple_spinner_dropdown_item,
                listOf("preview 270p", "preview 480p", "preview 720p")
            )
            setSelection(0)
            onItemSelectedListener = object : AdapterView.OnItemSelectedListener {
                override fun onItemSelected(p: AdapterView<*>?, v: View?, pos: Int, id: Long) {
                    val sizes = listOf(480 to 270, 854 to 480, 1280 to 720)
                    previewWidth = sizes[pos].first
                    previewHeight = sizes[pos].second
                    previewBitmap = null
                }

                override fun onNothingSelected(p: AdapterView<*>?) {}
            }
        }
        column.addView(previewSpinner, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, dp(38)))
        return column
    }

    private fun buildStatusBar(): View {
        val bar = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            setBackgroundColor(bgHeader)
            setPadding(dp(10), 0, dp(10), 0)
        }
        recBadge = label("", 11f, red).apply { typeface = Typeface.MONOSPACE }
        bar.addView(recBadge, LinearLayout.LayoutParams(ViewGroup.LayoutParams.WRAP_CONTENT, dp(24)))
        status = label("Ready", 11f, muted).apply { setPadding(dp(10), 0, 0, 0) }
        bar.addView(status, LinearLayout.LayoutParams(0, dp(24), 1f))
        progress = ProgressBar(this, null, android.R.attr.progressBarStyleHorizontal).apply {
            max = 100
            progress = 0
            visibility = View.INVISIBLE
        }
        bar.addView(progress, LinearLayout.LayoutParams(dp(90), dp(6)).apply { marginEnd = dp(10) })
        stats = label("", 10f, muted).apply { typeface = Typeface.MONOSPACE }
        bar.addView(stats, LinearLayout.LayoutParams(ViewGroup.LayoutParams.WRAP_CONTENT, dp(24)))
        return bar
    }

    // ----------------------------------------------------------------- scenes

    private fun loadScenes() {
        try {
            val info = JSONObject(Native.scenes(collectionJson))
            val scenesJson = info.getJSONArray("scenes")
            scenes = (0 until scenesJson.length()).map { index ->
                val scene = scenesJson.getJSONObject(index)
                val itemsJson = scene.getJSONArray("items")
                val items = (0 until itemsJson.length()).map { i ->
                    val item = itemsJson.getJSONObject(i)
                    ItemInfo(
                        item.getString("source"),
                        item.getString("name"),
                        item.getString("kind"),
                        item.optBoolean("audio"),
                        item.optBoolean("visible", true),
                        item.optBoolean("locked", false)
                    )
                }
                SceneInfo(scene.getString("name"), items)
            }
            audio = readAudio(info.optJSONArray("audio"))
            val problems = info.getJSONArray("problems")
            status.text = if (problems.length() > 0) {
                "collection: ${problems.length()} problem(s)"
            } else {
                "${scenes.size} scenes · ${audio.size} audio sources"
            }
        } catch (e: Throwable) {
            status.text = "cannot load collection: ${e.message}"
        }
        selectedScene = 0
        liveScene = 0
        rebuildSceneList()
        rebuildSources()
        rebuildMixer()
        updateSourceToolbar()
    }

    private fun readAudio(array: JSONArray?): List<AudioInfo> {
        if (array == null) return emptyList()
        return (0 until array.length()).map { i ->
            val o = array.getJSONObject(i)
            AudioInfo(
                o.getString("id"),
                o.getString("name"),
                o.optDouble("volume_db", 0.0).toFloat(),
                o.optBoolean("muted")
            )
        }
    }

    private fun rebuildSceneList() {
        scenesList.removeAllViews()
        scenes.forEachIndexed { index, scene ->
            val selected = index == selectedScene
            val live = index == liveScene
            val row = LinearLayout(this).apply {
                orientation = LinearLayout.HORIZONTAL
                gravity = Gravity.CENTER_VERTICAL
                setPadding(dp(10), 0, dp(8), 0)
                setBackgroundColor(if (selected) primary else bgBase)
                setOnClickListener { selectScene(index) }
            }
            row.addView(label(scene.name, 12f, textColor), LinearLayout.LayoutParams(0, dp(30), 1f))
            if (live) row.addView(label("LIVE", 9f, red, bold = true))
            scenesList.addView(row, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, dp(30)))
            scenesList.addView(
                View(this).apply { setBackgroundColor(grey4) },
                LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, 1)
            )
        }
    }

    private fun rebuildSources() {
        sourcesList.removeAllViews()
        val scene = scenes.getOrNull(selectedScene) ?: return
        scene.items.asReversed().forEach { item ->
            val selected = item.source == selectedSource
            val row = LinearLayout(this).apply {
                orientation = LinearLayout.HORIZONTAL
                gravity = Gravity.CENTER_VERTICAL
                setPadding(dp(8), 0, dp(8), 0)
                setBackgroundColor(if (selected) primary else bgBase)
                setOnClickListener {
                    selectedSource = item.source
                    rebuildSources()
                    updateSourceToolbar()
                }
            }
            val dot = View(this).apply {
                background = rounded(
                    when (item.kind) {
                        "Capture" -> Color.parseColor("#3DBEF5")
                        "Text" -> Color.parseColor("#EABC48")
                        "Audio" -> green
                        else -> Color.parseColor("#997FDC")
                    },
                    4f
                )
            }
            row.addView(dot, LinearLayout.LayoutParams(dp(8), dp(8)).apply { marginEnd = dp(8) })
            row.addView(
                label(item.name, 12f, if (item.visible) textColor else muted),
                LinearLayout.LayoutParams(0, dp(28), 1f)
            )
            row.addView(label(item.kind, 10f, muted))
            sourcesList.addView(row, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, dp(28)))
        }
    }

    private fun rebuildMixer() {
        mixerList.removeAllViews()
        for (source in audio) {
            val row = LinearLayout(this).apply {
                orientation = LinearLayout.HORIZONTAL
                gravity = Gravity.CENTER_VERTICAL
                setPadding(dp(8), 0, dp(8), 0)
            }
            val mute = label(if (source.muted) "M" else "●", 11f, if (source.muted) red else muted).apply {
                gravity = Gravity.CENTER
                setOnClickListener { toggleMute(source.id) }
            }
            row.addView(mute, LinearLayout.LayoutParams(dp(20), dp(26)))
            row.addView(label(source.name, 11f, textColor), LinearLayout.LayoutParams(dp(104), dp(26)))
            val meter = MeterBar(this)
            row.addView(
                meter,
                LinearLayout.LayoutParams(0, dp(10), 1f).apply {
                    marginStart = dp(4)
                    marginEnd = dp(6)
                }
            )
            val db = label("—", 10f, muted).apply { typeface = Typeface.MONOSPACE }
            row.addView(db, LinearLayout.LayoutParams(dp(48), dp(26)))
            mixerList.addView(row, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, dp(28)))
        }
    }

    private fun selectScene(index: Int) {
        if (index == selectedScene) return
        selectedScene = index
        rebuildSceneList()
        rebuildSources()
        updateSourceToolbar()
        updatePreviewLabel()
        if (!studioMode) startTransition(index)
    }

    private fun startTransition(index: Int) {
        if (index == liveScene) return
        transitionFrom = scenes.getOrNull(liveScene)?.name
        transitionStartedAt = SystemClock.elapsedRealtime()
        liveScene = index
        rebuildSceneList()
        updatePreviewLabel()
    }

    private fun runTransition() {
        startTransition(selectedScene)
    }

    private fun toggleStudioMode() {
        studioMode = !studioMode
        studioButton.text = if (studioMode) "Studio Mode: on" else "Studio Mode"
        studioButton.setBackgroundColor(if (studioMode) primary else bgInput)
        if (!studioMode && selectedScene != liveScene) startTransition(selectedScene)
        updatePreviewLabel()
    }

    private fun updatePreviewLabel() {
        programFrame.visibility = if (studioMode) View.VISIBLE else View.GONE
        previewLabel.text = if (studioMode) "Preview" else "Program"
        val shown = scenes.getOrNull(if (studioMode) selectedScene else liveScene)?.name ?: ""
        status.text = if (studioMode) {
            "preview $shown · program ${scenes.getOrNull(liveScene)?.name}"
        } else {
            "program $shown"
        }
    }

    private fun updateSourceToolbar() {
        val item = scenes.getOrNull(selectedScene)?.items?.firstOrNull { it.source == selectedSource }
        sourceName.text = if (item == null) "No source selected" else "${item.name}  ·  ${item.kind}"
    }

    private fun toggleMute(id: String) {
        val index = audio.indexOfFirst { it.id == id }
        if (index < 0) return
        val source = audio[index]
        audio = audio.toMutableList().also { it[index] = source.copy(muted = !source.muted) }
        rebuildMixer()
        status.text = "${source.name} ${if (source.muted) "unmuted" else "muted"} · preview only"
    }

    private fun showBenchmark() {
        status.text = "benchmarking…"
        thread(name = "rrs-bench") {
            val ping = try {
                Native.ping(2_000_000)
            } catch (e: Throwable) {
                -1.0
            }
            val render = try {
                Native.bench(collectionJson, scenes.getOrNull(liveScene)?.name ?: "Main", 480, 270, 1)
            } catch (e: Throwable) {
                "n/a"
            }
            runOnUiThread {
                status.text = "benchmark done"
                AlertDialog.Builder(this)
                    .setTitle("Render benchmark")
                    .setMessage(
                        """
                        Native f32 loop, 2M iterations   ${String.format(Locale.US, "%.0f", ping)} ms
                        Frame render, 480x270            $render ms

                        The frame is composited by rrs-core: every layer is a
                        full RGBA blend, so the number scales with canvas area
                        and layer count. An emulator without KVM runs this
                        roughly 1000x slower than a phone CPU.
                        """.trimIndent()
                    )
                    .setPositiveButton("Close", null)
                    .show()
            }
        }
    }

    private fun showSourceDialog(tab: String) {
        val item = scenes.getOrNull(selectedScene)?.items?.firstOrNull { it.source == selectedSource }
        if (item == null) {
            status.text = "select a source first"
            return
        }
        val body = when (tab) {
            "Transform" -> """
                Position   70, 60
                Scale      1.00 x 1.00
                Rotation   0.0°
                Alignment  Top left
                Bounding   None
                Crop       0, 0, 0, 0
            """.trimIndent()
            "Filters" -> "Color Correction\n  brightness 0.02 · contrast 1.08 · saturation 1.15"
            else -> """
                Name     ${item.name}
                Type     ${item.kind}
                Source   ${item.source}
                Visible  ${if (item.visible) "yes" else "no"}
                Locked   ${if (item.locked) "yes" else "no"}
            """.trimIndent()
        }
        AlertDialog.Builder(this)
            .setTitle("$tab — ${item.name}")
            .setMessage(body)
            .setPositiveButton("Close", null)
            .show()
    }

    // ---------------------------------------------------------------- preview

    private fun startPreviewLoop() {
        thread(name = "rrs-preview", isDaemon = true) {
            Process.setThreadPriority(Process.THREAD_PRIORITY_BACKGROUND)
            var frames = 0
            var windowStart = SystemClock.elapsedRealtime()
            while (running.get()) {
                val frameStart = SystemClock.elapsedRealtime()
                val w = previewWidth
                val h = previewHeight
                val t = elapsed()
                val sceneIndex = if (studioMode) selectedScene else liveScene
                val scene = scenes.getOrNull(sceneIndex)?.name ?: "Main"
                val from = transitionFrom
                val bytes = try {
                    if (from != null) {
                        val progress =
                            (SystemClock.elapsedRealtime() - transitionStartedAt) / transitionMs.toDouble()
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
                if (bytes != null && bytes.size == w * h * 4) {
                    val bitmap = previewBitmap?.takeIf { it.width == w && it.height == h }
                        ?: Bitmap.createBitmap(w, h, Bitmap.Config.ARGB_8888).also { previewBitmap = it }
                    bitmap.copyPixelsFromBuffer(ByteBuffer.wrap(bytes))
                    preview.post { preview.setFrame(bitmap) }
                    // Studio mode also shows the program output: same size, one
                    // extra composite of the live scene.
                    if (studioMode) {
                        val liveName = scenes.getOrNull(liveScene)?.name ?: "Main"
                        val liveBytes = try {
                            Native.renderRgba(collectionJson, liveName, t, w, h)
                        } catch (e: Throwable) {
                            null
                        }
                        if (liveBytes != null && liveBytes.size == w * h * 4) {
                            val liveBitmap = programBitmap?.takeIf { it.width == w && it.height == h }
                                ?: Bitmap.createBitmap(w, h, Bitmap.Config.ARGB_8888).also { programBitmap = it }
                            liveBitmap.copyPixelsFromBuffer(ByteBuffer.wrap(liveBytes))
                            program.post { program.setFrame(liveBitmap) }
                        }
                    }
                }
                frames++
                val now = SystemClock.elapsedRealtime()
                lastFrameMs = now - frameStart
                if (now - windowStart >= 1000) {
                    measuredFps = frames * 1000.0 / (now - windowStart)
                    frames = 0
                    windowStart = now
                    updateStats()
                }
                val budget = 83 - lastFrameMs
                if (budget > 0) Thread.sleep(budget)
            }
        }
    }

    private fun startMeterLoop() {
        thread(name = "rrs-meters", isDaemon = true) {
            Process.setThreadPriority(Process.THREAD_PRIORITY_BACKGROUND)
            while (running.get()) {
                val levels = try {
                    val array = JSONArray(Native.mixerLevels(collectionJson, elapsed()))
                    (0 until array.length()).map { i ->
                        val o = array.getJSONObject(i)
                        o.getString("id") to o.getDouble("db").toFloat()
                    }
                } catch (e: Throwable) {
                    emptyList()
                }
                if (levels.isNotEmpty()) {
                    runOnUiThread {
                        for (i in 0 until mixerList.childCount) {
                            val row = mixerList.getChildAt(i) as? LinearLayout ?: continue
                            val meter = row.getChildAt(2) as? MeterBar ?: continue
                            val db = row.getChildAt(3) as? TextView ?: continue
                            val entry = levels.getOrNull(i) ?: continue
                            val muted = audio.getOrNull(i)?.muted ?: false
                            val level = if (muted) -60f else entry.second
                            meter.level = level
                            db.text = if (muted) "muted" else String.format(Locale.US, "%.1f dB", level)
                        }
                    }
                }
                if (recording.get()) {
                    val ms = SystemClock.elapsedRealtime() - recordStartedAt
                    runOnUiThread {
                        recBadge.text = String.format(Locale.US, "● REC %02d:%02d", ms / 60000, (ms / 1000) % 60)
                    }
                }
                Thread.sleep(250)
            }
        }
    }

    private fun updateStats() {
        runOnUiThread {
            stats.text = String.format(
                Locale.US,
                "%.1f fps · %d ms · %dx%d",
                measuredFps,
                lastFrameMs,
                previewWidth,
                previewHeight
            )
        }
    }

    // -------------------------------------------------------------- recording

    private fun toggleRecording() {
        if (recording.get()) {
            recording.set(false)
            recordButton.text = "Start Recording"
            recordButton.setBackgroundColor(bgInput)
            status.text = "stopping…"
            return
        }
        val preset = outputPresets[outputPreset]
        val width = preset.width
        val height = preset.height
        val seconds = preset.seconds
        val fps = preset.fps
        val name = "RRS-" + SimpleDateFormat("yyyyMMdd-HHmmss", Locale.US).format(Date()) + ".mp4"
        val dir = getExternalFilesDir(null) ?: filesDir
        val file = File(dir, name)
        val scene = scenes.getOrNull(liveScene)?.name ?: "Main"
        val json = collectionJson
        recording.set(true)
        recordStartedAt = SystemClock.elapsedRealtime()
        recordButton.text = "Stop Recording"
        recordButton.setBackgroundColor(Color.parseColor("#2E7D4F"))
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
                    recordButton.text = "Start Recording"
                    recordButton.setBackgroundColor(bgInput)
                    progress.visibility = View.INVISIBLE
                    recBadge.text = ""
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
        val scene = scenes.getOrNull(liveScene)?.name ?: "Main"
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
