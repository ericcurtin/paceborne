// SPDX-License-Identifier: Apache-2.0
package io.github.ericcurtin.paceborne

import android.Manifest
import android.annotation.SuppressLint
import android.app.KeyguardManager
import android.content.ActivityNotFoundException
import android.content.Intent
import android.content.MutableContextWrapper
import android.content.pm.PackageManager
import android.content.res.Configuration
import android.graphics.Color
import android.hardware.biometrics.BiometricManager.Authenticators
import android.hardware.biometrics.BiometricPrompt
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.os.CancellationSignal
import android.os.Handler
import android.os.Looper
import android.os.Process
import android.view.ViewGroup
import android.view.WindowManager
import android.webkit.WebView
import androidx.activity.addCallback
import androidx.activity.result.contract.ActivityResultContracts
import androidx.core.content.FileProvider
import androidx.core.content.IntentCompat
import androidx.core.view.ViewCompat
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import dev.dioxus.main.RustWebView
import dev.dioxus.main.WryActivity
import java.io.File
import kotlin.concurrent.thread
import kotlin.math.roundToInt
import org.json.JSONArray
import org.json.JSONObject

/** Brings the field that is being filled in above the keyboard. */
private const val SHOW_FIELD = "{ const field = document.activeElement;" +
    "if (field?.matches('input, textarea')) field.scrollIntoView({ block: 'nearest' }); }"

/** The screen itself. "MainActivity" is one of its symbols in the manifest and can be switched off. */
class Screen : MainActivity()

abstract class MainActivity : WryActivity() {
    // The page keeps its own history and is told about the Back button.
    override val handleBackNavigation = true

    // True when Android made this screen anew while the app runs. The page then comes from the screen before.
    final override var kept = false
        private set

    private val permissions = registerForActivityResult(ActivityResultContracts.RequestMultiplePermissions()) { result ->
        val granted = JSONArray(result.filterValues { it }.keys)
        val refused = JSONArray(result.filterValues { !it }.keys)
        Native.event(JSONObject().put("permissions", JSONObject().put("granted", granted).put("refused", refused)).toString())
    }

    private val picker = registerForActivityResult(ActivityResultContracts.OpenMultipleDocuments()) { uris ->
        Bridge.picked(this, uris)
    }

    private val camera = registerForActivityResult(ActivityResultContracts.TakePicture()) { taken ->
        val files = JSONArray()
        if (taken) files.put(shot().path)
        Native.event(JSONObject().put("picked", files).toString())
    }

    private val cameraAsked = registerForActivityResult(ActivityResultContracts.RequestPermission()) { given ->
        if (given) photo() else pick(arrayOf("image/*"))
    }

    private var saving: String? = null
    private lateinit var firstFrame: FirstFrame
    private var page: WebView? = null
    private var density = 0
    private var keyboard = 0

    private val place = registerForActivityResult(ActivityResultContracts.StartActivityForResult()) { result ->
        val to = result.data?.data
        saving?.let { name -> if (to != null) Bridge.save(this, name, to) }
    }

    private val code = registerForActivityResult(ActivityResultContracts.StartActivityForResult()) { result ->
        unlocked(result.resultCode == RESULT_OK)
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        firstFrame = FirstFrame(this)
        density = resources.configuration.densityDpi
        thread(name = "voices") { App.unpackVoices(applicationContext) }
        val before = Bridge.activity
        kept = before != null
        Bridge.activity = this
        Native.attach(filesDir.path, Bridge::class.java)
        WindowCompat.setDecorFitsSystemWindows(window, false)
        super.onCreate(savedInstanceState)
        before?.let(::takeOver)
        saving = savedInstanceState?.getString("saving")
        // A start from the list of recent apps, or after the system ended the app, brings the old request again.
        val old = intent.flags and Intent.FLAG_ACTIVITY_LAUNCHED_FROM_HISTORY != 0
        if (savedInstanceState == null && !old) open(intent)
    }

    private fun takeOver(before: MainActivity) {
        window.decorView.keepScreenOn = before.window.decorView.keepScreenOn
        window.setFlags(before.window.attributes.flags, WindowManager.LayoutParams.FLAG_SECURE)
        val old = WindowCompat.getInsetsController(before.window, before.window.decorView)
        val new = WindowCompat.getInsetsController(window, window.decorView)
        new.isAppearanceLightStatusBars = old.isAppearanceLightStatusBars
        new.isAppearanceLightNavigationBars = old.isAppearanceLightNavigationBars
        before.page?.let(::moveIn)
        before.page = null
    }

    private fun moveIn(webView: WebView) {
        (webView.parent as? ViewGroup)?.removeView(webView)
        (webView.context as MutableContextWrapper).baseContext = this
        setWebView(webView as RustWebView)
        setContentView(webView)
    }

    override fun onWebViewCreate(webView: WebView) {
        // The web view was ordered by a screen that has been replaced since. That one still puts it into its window.
        if (Bridge.activity !== this) Handler(Looper.getMainLooper()).post { Bridge.activity?.moveIn(webView) }
        // The page says when it has something to go back to; else the system takes the app away. With the history of
        // the web view, Back left the app from every page on Android 16.
        Bridge.back = onBackPressedDispatcher.addCallback(this, enabled = Bridge.back?.isEnabled == true) {
            Native.event(JSONObject().put("back", true).toString())
        }
        page = webView
        textSize(resources.configuration.fontScale)
        if (kept) firstFrame.draw(webView) else firstFrame.waitFor(webView)
        webView.setBackgroundColor(Color.TRANSPARENT)
        webView.isVerticalScrollBarEnabled = false
        webView.overScrollMode = WebView.OVER_SCROLL_NEVER
        // The page draws below the bars. Not every web view tells it how much, so the app does.
        ViewCompat.setOnApplyWindowInsetsListener(webView) { _, insets ->
            tell(insets)
            WindowInsetsCompat.CONSUMED
        }
    }

    /** Tells the page its edges once more. What was said while it was loading is lost. */
    fun tellEdges() {
        page?.let { ViewCompat.getRootWindowInsets(it) }?.let(::tell)
    }

    private fun tell(insets: WindowInsetsCompat) {
        val bars = insets.getInsets(WindowInsetsCompat.Type.systemBars() or WindowInsetsCompat.Type.displayCutout())
        val keys = insets.getInsets(WindowInsetsCompat.Type.ime())
        val scale = resources.displayMetrics.density
        val sizes = mapOf(
            "top" to bars.top / scale,
            "bottom" to bars.bottom / scale,
            "left" to bars.left / scale,
            "right" to bars.right / scale,
            "keyboard" to (keys.bottom - bars.bottom).coerceAtLeast(0) / scale,
        )
        // Straight to the page: the app itself can still be busy, above all at the first start after an update.
        val style = sizes.entries.joinToString("") { (name, size) ->
            "document.documentElement.style.setProperty('--$name', '${size}px');"
        }
        val typing = "document.documentElement.classList.toggle('typing', ${keys.bottom > bars.bottom});"
        page?.evaluateJavascript(style + typing + if (keys.bottom > keyboard) SHOW_FIELD else "", null)
        keyboard = keys.bottom
        Native.event(JSONObject().put("insets", JSONObject(sizes)).toString())
    }

    /** All sizes of the page follow its text size. With the zoom of the web view alone, words grow and their boxes do not. */
    private fun textSize(scale: Float) {
        val settings = page?.settings ?: return
        settings.textZoom = 100
        settings.defaultFontSize = (16 * scale).roundToInt()
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        open(intent)
    }

    override fun onSaveInstanceState(state: Bundle) {
        super.onSaveInstanceState(state)
        state.putString("saving", saving)
    }

    private fun open(intent: Intent?) {
        val files = intent?.let { files(it) }.orEmpty()
        if (files.isNotEmpty()) {
            Native.event("{\"open\":\"data\"}")
            return Bridge.picked(this, files)
        }
        val screen = intent?.getStringExtra("open") ?: when (intent?.action) {
            "androidx.health.ACTION_SHOW_PERMISSIONS_RATIONALE", Intent.ACTION_VIEW_PERMISSION_USAGE -> "health-privacy"
            "$packageName.START" -> "said:start:${intent.getStringExtra("sport").orEmpty()}"
            "$packageName.PAUSE" -> "said:pause"
            "$packageName.RESUME" -> "said:resume"
            "$packageName.FINISH" -> "said:finish"
            else -> return
        }
        Native.event(JSONObject().put("open", screen).toString())
    }

    /** Files that another app opens with this one or sends to it. */
    private fun files(intent: Intent): List<Uri> {
        val all = when (intent.action) {
            Intent.ACTION_VIEW -> listOfNotNull(intent.data)
            Intent.ACTION_SEND -> listOfNotNull(IntentCompat.getParcelableExtra(intent, Intent.EXTRA_STREAM, Uri::class.java))
            Intent.ACTION_SEND_MULTIPLE ->
                IntentCompat.getParcelableArrayListExtra(intent, Intent.EXTRA_STREAM, Uri::class.java).orEmpty()
            else -> emptyList()
        }
        // Another app must not make this one read its own private files.
        return all.filter { it.scheme == "content" && it.authority != "$packageName.files" }
    }

    override fun onResume() {
        super.onResume()
        Bridge.front(this, true)
        tellEdges()
        Native.event("{\"resumed\":true}")
    }

    override fun onPause() {
        super.onPause()
        Bridge.front(this, false)
        Native.event("{\"resumed\":false}")
    }

    override fun onConfigurationChanged(newConfig: Configuration) {
        super.onConfigurationChanged(newConfig)
        val dark = newConfig.uiMode and Configuration.UI_MODE_NIGHT_MASK == Configuration.UI_MODE_NIGHT_YES
        Bridge.bars(dark)
        textSize(newConfig.fontScale)
        if (newConfig.densityDpi != density) {
            density = newConfig.densityDpi
            page?.let(::measureAgain)
        }
    }

    /** The web view takes a new display size setting over only when its own size changes. */
    private fun measureAgain(webView: WebView) {
        val height = webView.height
        webView.layoutParams = webView.layoutParams.apply { this.height = height - 1 }
        webView.postDelayed({
            webView.layoutParams = webView.layoutParams.apply { this.height = ViewGroup.LayoutParams.MATCH_PARENT }
            ViewCompat.requestApplyInsets(webView)
        }, 100)
    }

    override fun onDestroy() {
        super.onDestroy()
        // The web view cannot start twice in one process. The recording has a process of its own.
        // Without an end the system will make a new screen, which takes the page over from this one.
        if (isFinishing && Bridge.activity === this) Process.killProcess(Process.myPid())
    }

    private fun unlocked(good: Boolean) = Native.event("{\"unlocked\":$good}")

    /** Asks for the fingerprint, the face or the code that opens the phone. */
    @SuppressLint("MissingPermission")
    fun unlock() {
        val keys = getSystemService(KeyguardManager::class.java)
        // Somebody took the lock off the phone, which only its owner can do.
        if (!keys.isDeviceSecure) return unlocked(true)
        if (Build.VERSION.SDK_INT < 30) {
            @Suppress("DEPRECATION")
            return code.launch(keys.createConfirmDeviceCredentialIntent("Paceborne", null))
        }
        BiometricPrompt.Builder(this)
            .setTitle(getString(R.string.unlock))
            .setAllowedAuthenticators(Authenticators.BIOMETRIC_WEAK or Authenticators.DEVICE_CREDENTIAL)
            .setConfirmationRequired(false)
            .build()
            .authenticate(CancellationSignal(), mainExecutor, object : BiometricPrompt.AuthenticationCallback() {
                override fun onAuthenticationSucceeded(result: BiometricPrompt.AuthenticationResult) = unlocked(true)

                override fun onAuthenticationError(errorCode: Int, errString: CharSequence) = unlocked(false)
            })
    }

    fun ask(names: Array<String>) = permissions.launch(names)

    /** Asks where a file of the share folder is to be kept. */
    fun save(name: String, type: String) {
        saving = name
        place.launch(
            Intent(Intent.ACTION_CREATE_DOCUMENT).addCategory(Intent.CATEGORY_OPENABLE).setType(type)
                .putExtra(Intent.EXTRA_TITLE, name),
        )
    }

    fun pick(types: Array<String>) = picker.launch(types)

    private fun shot() = File(File(cacheDir, "share").apply { mkdirs() }, "shot.jpg")

    /**
     * Takes a picture with the camera app. Without one it can still be chosen. The system refuses this to
     * an app that could use the camera itself and was not allowed to.
     */
    fun photo() {
        if (!has(Manifest.permission.CAMERA)) return cameraAsked.launch(Manifest.permission.CAMERA)
        try {
            camera.launch(FileProvider.getUriForFile(this, "$packageName.files", shot()))
        } catch (_: ActivityNotFoundException) {
            pick(arrayOf("image/*"))
        }
    }

    fun has(name: String) = checkSelfPermission(name) == PackageManager.PERMISSION_GRANTED
}
