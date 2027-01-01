// SPDX-License-Identifier: Apache-2.0
package io.github.ericcurtin.paceborne

import android.Manifest
import android.annotation.SuppressLint
import android.app.Activity
import android.content.pm.PackageManager
import android.graphics.Color
import android.graphics.ImageFormat
import android.graphics.drawable.GradientDrawable
import android.hardware.camera2.CameraCaptureSession
import android.hardware.camera2.CameraCharacteristics
import android.hardware.camera2.CameraDevice
import android.hardware.camera2.CameraManager
import android.hardware.camera2.CaptureRequest
import android.media.Image
import android.media.ImageReader
import android.os.Build
import android.os.Bundle
import android.os.Handler
import android.os.HandlerThread
import android.util.Size
import android.view.Gravity
import android.view.HapticFeedbackConstants
import android.view.SurfaceHolder
import android.view.SurfaceView
import android.view.View
import android.view.WindowManager
import android.widget.Button
import android.widget.FrameLayout
import android.widget.LinearLayout
import android.widget.TextView
import org.json.JSONObject

/** Shows what the camera sees until there is a barcode in it. No picture leaves this class, only the digits. */
class ScanActivity : Activity(), SurfaceHolder.Callback {
    private val thread = HandlerThread("scan").apply { start() }
    private val handler by lazy { Handler(thread.looper) }
    private lateinit var all: FrameLayout
    private lateinit var view: SurfaceView
    private lateinit var words: TextView
    private lateinit var light: Button
    private lateinit var frame: View
    private var size = Size(1280, 720)
    private var sideways = true
    private var ready = false
    private var shines = false
    private var device: CameraDevice? = null
    private var session: CameraCaptureSession? = null
    private var request: CaptureRequest.Builder? = null
    private var reader: ImageReader? = null
    private var grey = ByteArray(0)

    @Volatile private var done = false

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        window.addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
        dark()
        view = SurfaceView(this)
        words = TextView(this).apply {
            text = "Hold the barcode inside the frame"
            textSize = 18f
            setTextColor(Color.WHITE)
            gravity = Gravity.CENTER
            background = round(0xB3000000.toInt(), 16)
            setPadding(dp(16), dp(12), dp(16), dp(12))
            accessibilityLiveRegion = View.ACCESSIBILITY_LIVE_REGION_POLITE
        }
        light = button("Light on", 0xCC171D24.toInt(), Color.WHITE) { shine() }
        light.visibility = View.GONE
        val close = button("Close", getColor(R.color.lamp), getColor(R.color.lamp_ink)) { finish() }
        frame = View(this).apply {
            background = GradientDrawable().apply {
                setStroke(dp(3), Color.WHITE)
                cornerRadius = dp(20).toFloat()
            }
        }
        val buttons = LinearLayout(this).apply {
            addView(light, LinearLayout.LayoutParams(0, dp(56), 1f).apply { marginEnd = dp(12) })
            addView(close, LinearLayout.LayoutParams(0, dp(56), 1f))
        }
        val above = FrameLayout(this).apply {
            addView(words, FrameLayout.LayoutParams(-2, -2, Gravity.TOP or Gravity.CENTER_HORIZONTAL))
            addView(buttons, FrameLayout.LayoutParams(-1, -2, Gravity.BOTTOM))
        }
        all = FrameLayout(this).apply {
            setBackgroundColor(Color.BLACK)
            addView(view, FrameLayout.LayoutParams(-1, -1, Gravity.CENTER))
            addView(frame, FrameLayout.LayoutParams(dp(300), dp(190), Gravity.CENTER))
            addView(above, FrameLayout.LayoutParams(-1, -1))
        }
        all.setOnApplyWindowInsetsListener { _, insets ->
            @Suppress("DEPRECATION")
            above.setPadding(
                insets.systemWindowInsetLeft + dp(20), insets.systemWindowInsetTop + dp(20),
                insets.systemWindowInsetRight + dp(20), insets.systemWindowInsetBottom + dp(20),
            )
            insets
        }
        all.addOnLayoutChangeListener { _, left, top, right, bottom, _, _, _, _ -> fill(right - left, bottom - top) }
        setContentView(all)
        if (checkSelfPermission(Manifest.permission.CAMERA) == PackageManager.PERMISSION_GRANTED) prepare()
        else if (savedInstanceState == null) requestPermissions(arrayOf(Manifest.permission.CAMERA), 1)
    }

    override fun onRequestPermissionsResult(code: Int, names: Array<String>, results: IntArray) {
        if (results.firstOrNull() == PackageManager.PERMISSION_GRANTED) prepare()
        else {
            frame.visibility = View.GONE
            words.text = "Paceborne may not use the camera. Type the digits, or allow it in the settings of the phone."
        }
    }

    /** The page is black in every look, so the bars of the system are too. */
    @Suppress("DEPRECATION")
    private fun dark() {
        window.decorView.systemUiVisibility = 0
        window.navigationBarColor = Color.BLACK
        if (Build.VERSION.SDK_INT >= 29) window.isNavigationBarContrastEnforced = false
    }

    /** Makes the preview as large as the screen needs, without stretching it. */
    private fun fill(wide: Int, high: Int) {
        @Suppress("DEPRECATION")
        val upright = windowManager.defaultDisplay.rotation % 2 == 0
        val (w, h) = if (upright == sideways) size.height to size.width else size.width to size.height
        val by = maxOf(wide.toFloat() / w, high.toFloat() / h)
        val (to, down) = (w * by).toInt() to (h * by).toInt()
        val now = view.layoutParams
        if (now.width == to && now.height == down) return
        view.post { view.layoutParams = FrameLayout.LayoutParams(to, down, Gravity.CENTER) }
    }

    private var id = ""

    private fun prepare() {
        try {
            val manager = getSystemService(CameraManager::class.java)
            val (name, about) = manager.cameraIdList.map { it to manager.getCameraCharacteristics(it) }.run {
                firstOrNull { it.second.get(CameraCharacteristics.LENS_FACING) == CameraCharacteristics.LENS_FACING_BACK } ?: first()
            }
            id = name
            sideways = (about.get(CameraCharacteristics.SENSOR_ORIENTATION) ?: 90) % 180 != 0
            light.visibility = if (about.get(CameraCharacteristics.FLASH_INFO_AVAILABLE) == true) View.VISIBLE else View.GONE
            // Thin lines need the points, but more than this only takes time.
            size = about.get(CameraCharacteristics.SCALER_STREAM_CONFIGURATION_MAP)!!.getOutputSizes(ImageFormat.YUV_420_888)
                .filter { it.width <= 1280 && it.height <= 960 }.maxByOrNull { it.width * it.height } ?: Size(640, 480)
            ready = true
            fill(all.width, all.height)
            view.holder.setFixedSize(size.width, size.height)
            view.holder.addCallback(this)
            if (view.holder.surface.isValid) open()
        } catch (_: Exception) {
            failed()
        }
    }

    override fun surfaceCreated(holder: SurfaceHolder) = open()

    override fun surfaceChanged(holder: SurfaceHolder, format: Int, width: Int, height: Int) = Unit

    override fun surfaceDestroyed(holder: SurfaceHolder) = close()

    @SuppressLint("MissingPermission")
    private fun open() {
        if (!ready || reader != null || done) return
        val pictures = ImageReader.newInstance(size.width, size.height, ImageFormat.YUV_420_888, 3)
        pictures.setOnImageAvailableListener({ it.acquireLatestImage()?.use(::look) }, handler)
        reader = pictures
        try {
            getSystemService(CameraManager::class.java).openCamera(id, object : CameraDevice.StateCallback() {
                override fun onOpened(camera: CameraDevice) {
                    if (reader !== pictures) return camera.close()
                    device = camera
                    try {
                        begin(camera, pictures)
                    } catch (_: Exception) {
                        failed()
                    }
                }

                override fun onDisconnected(camera: CameraDevice) = failed()

                override fun onError(camera: CameraDevice, error: Int) = failed()
            }, Handler(mainLooper))
        } catch (_: Exception) {
            failed()
        }
    }

    private fun begin(camera: CameraDevice, pictures: ImageReader) {
        val all = camera.createCaptureRequest(CameraDevice.TEMPLATE_PREVIEW)
        all.addTarget(view.holder.surface)
        all.addTarget(pictures.surface)
        all.set(CaptureRequest.CONTROL_AF_MODE, CaptureRequest.CONTROL_AF_MODE_CONTINUOUS_PICTURE)
        request = all
        @Suppress("DEPRECATION")
        camera.createCaptureSession(listOf(view.holder.surface, pictures.surface), object : CameraCaptureSession.StateCallback() {
            override fun onConfigured(ready: CameraCaptureSession) {
                session = ready
                again()
            }

            override fun onConfigureFailed(session: CameraCaptureSession) = failed()
        }, Handler(mainLooper))
    }

    private fun again() {
        try {
            session?.setRepeatingRequest(request!!.build(), null, null)
        } catch (_: Exception) {
            failed()
        }
    }

    private fun shine() {
        shines = !shines
        light.text = if (shines) "Light off" else "Light on"
        request?.set(CaptureRequest.FLASH_MODE, if (shines) CaptureRequest.FLASH_MODE_TORCH else CaptureRequest.FLASH_MODE_OFF)
        again()
    }

    private fun look(image: Image) {
        if (done) return
        val plane = image.planes[0]
        val bytes = plane.buffer
        if (grey.size != bytes.remaining()) grey = ByteArray(bytes.remaining())
        bytes.get(grey)
        val code = Native.barcode(grey, image.width, image.height, plane.rowStride)
        if (code.isEmpty()) return
        done = true
        runOnUiThread {
            val feel = if (Build.VERSION.SDK_INT >= 30) HapticFeedbackConstants.CONFIRM else HapticFeedbackConstants.VIRTUAL_KEY
            all.performHapticFeedback(feel)
            Native.event(JSONObject().put("scanned", code).toString())
            finish()
        }
    }

    private fun failed() {
        close()
        if (!done) words.text = "The camera does not answer. Another app may be using it. You can type the digits."
    }

    private fun close() {
        session = null
        device?.close()
        device = null
        reader?.let { old -> handler.post { old.close() } }
        reader = null
    }

    override fun onDestroy() {
        close()
        thread.quitSafely()
        if (isFinishing && !done) Native.event("{\"scanned\":\"\"}")
        super.onDestroy()
    }

    private fun button(what: String, ground: Int, ink: Int, press: () -> Unit) = Button(this).apply {
        text = what
        isAllCaps = false
        textSize = 17f
        setTextColor(ink)
        stateListAnimator = null
        background = round(ground, 16)
        setOnClickListener { press() }
    }

    private fun round(colour: Int, radius: Int) = GradientDrawable().apply {
        setColor(colour)
        cornerRadius = dp(radius).toFloat()
    }

    private fun dp(n: Int) = (n * resources.displayMetrics.density).toInt()
}
