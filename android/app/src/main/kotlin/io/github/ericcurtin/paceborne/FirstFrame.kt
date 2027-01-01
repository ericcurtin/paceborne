// SPDX-License-Identifier: Apache-2.0
package io.github.ericcurtin.paceborne

import android.graphics.drawable.ColorDrawable
import android.graphics.drawable.Drawable
import android.graphics.drawable.LayerDrawable
import android.os.Build
import android.util.Log
import android.view.Gravity
import android.view.ViewTreeObserver
import android.webkit.JavascriptInterface
import android.webkit.WebView
import androidx.annotation.OptIn
import androidx.webkit.WebViewCompat
import androidx.webkit.WebViewFeature
import androidx.webkit.WebViewStartUpConfig

/**
 * The system shows its start picture until the first frame of the app. Frames of a page without words
 * would only cost time and show an empty screen, so the first frame waits for the words. The web view
 * fills its page only after a first frame, so the app draws the same picture over that one.
 */
class FirstFrame(private val activity: MainActivity) {
    private val root = activity.window.decorView
    private val hold = ViewTreeObserver.OnPreDrawListener { drawing }
    private var drawing = false

    init {
        Health.rest(2 * LONGEST_MS)
        // From the very start, for a busy phone draws a frame before there is a web view.
        root.foreground = picture()
        root.viewTreeObserver.addOnPreDrawListener(hold)
        warmUp()
    }

    fun waitFor(webView: WebView) {
        if (!WebViewFeature.isFeatureSupported(WebViewFeature.DOCUMENT_START_SCRIPT)) return draw(webView)
        root.postDelayed({ draw(webView) }, LONGEST_MS)
        webView.addJavascriptInterface(object {
            @JavascriptInterface
            fun filled() {
                webView.post {
                    Bridge.activity?.tellEdges()
                    ready(webView) { draw(webView) }
                }
            }
        }, "start")
        WebViewCompat.addDocumentStartJavaScript(webView, FILLED, setOf("*"))
    }

    fun draw(webView: WebView) {
        if (drawing) return
        drawing = true
        root.viewTreeObserver.removeOnPreDrawListener(hold)
        root.invalidate()
        root.postOnAnimation { ready(webView, ::seen) }
        root.postDelayed(::seen, LONGEST_MS)
    }

    private fun seen() {
        if (root.foreground == null) return
        root.foreground = null
        // The web view draws its page only now, and the first time that can take more than a second.
        if (Build.VERSION.SDK_INT < 29) told() else root.viewTreeObserver.registerFrameCommitCallback(::told)
        Health.rest(0)
    }

    private fun told() {
        Log.i("Paceborne", "mark: page on the screen")
    }

    /** What the system shows from Android 12 on: the chosen symbol in the middle of the page colour. */
    private fun picture(): Drawable {
        val page = ColorDrawable(activity.getColor(R.color.page))
        if (Build.VERSION.SDK_INT < 31) return page
        val side = (ICON_DP * activity.resources.displayMetrics.density).toInt()
        val packages = activity.packageManager
        val icon = activity.intent.component?.let { runCatching { packages.getActivityIcon(it) }.getOrNull() }
        return LayerDrawable(arrayOf(page, icon ?: activity.applicationInfo.loadIcon(packages))).apply {
            setLayerSize(1, side, side)
            setLayerGravity(1, Gravity.CENTER)
        }
    }

    private fun ready(webView: WebView, then: () -> Unit) =
        webView.postVisualStateCallback(0, object : WebView.VisualStateCallback() {
            override fun onComplete(id: Long) = then()
        })

    /** Loads the web view while the activity starts, for the two can go on side by side. */
    @OptIn(WebViewCompat.ExperimentalAsyncStartUp::class)
    private fun warmUp() {
        val config = WebViewStartUpConfig.Builder { Thread(it, "web view").start() }.setShouldRunUiThreadStartUpTasks(false)
        WebViewCompat.startUpWebView(activity.applicationContext, config.build()) {}
    }

    private companion object {
        const val ICON_DP = 160

        /** A page that fails to come must not keep the start picture for ever. */
        const val LONGEST_MS = 15_000L

        /** Tells once when the page has something to show. */
        const val FILLED = """
            new MutationObserver((_, watch) => {
                if (!document.querySelector('#before > *, #main > *')) return;
                watch.disconnect();
                start.filled();
            }).observe(document, { childList: true, subtree: true });
        """
    }
}
