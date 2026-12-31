// SPDX-License-Identifier: Apache-2.0
package io.github.ericcurtin.paceborne

import android.annotation.SuppressLint
import android.app.Activity
import android.graphics.ImageFormat
import android.hardware.camera2.CameraCaptureSession
import android.hardware.camera2.CameraCharacteristics
import android.hardware.camera2.CameraDevice
import android.hardware.camera2.CameraManager
import android.hardware.camera2.CaptureRequest
import android.media.Image
import android.media.ImageReader
import android.os.Handler
import android.os.HandlerThread
import android.util.Range
import android.util.Size
import org.json.JSONObject

/**
 * Pictures of a camera as a few numbers: the brightness of a coarse grid and the colour of the whole.
 * The camera on the back shines its lamp, for a fingertip on the lens. No picture leaves this class.
 */
@SuppressLint("MissingPermission")
class Camera(activity: Activity, private val front: Boolean) {
    private val thread = HandlerThread("camera").apply { start() }
    private val handler = Handler(thread.looper)
    private var device: CameraDevice? = null
    private var session: CameraCaptureSession? = null
    private var request: CaptureRequest.Builder? = null
    private var reader: ImageReader? = null
    private var turn = 0
    private var last = 0L

    @Volatile private var closed = false

    init {
        @Suppress("DEPRECATION")
        val screen = activity.windowManager.defaultDisplay.rotation * 90
        handler.post {
            try {
                open(activity.getSystemService(CameraManager::class.java), screen)
            } catch (_: Exception) {
                failed()
            }
        }
    }

    private fun open(manager: CameraManager, screen: Int) {
        val facing = if (front) CameraCharacteristics.LENS_FACING_FRONT else CameraCharacteristics.LENS_FACING_BACK
        val (id, about) = manager.cameraIdList.map { it to manager.getCameraCharacteristics(it) }.first { (_, c) ->
            c.get(CameraCharacteristics.LENS_FACING) == facing &&
                (front || c.get(CameraCharacteristics.FLASH_INFO_AVAILABLE) == true)
        }
        val sensor = about.get(CameraCharacteristics.SENSOR_ORIENTATION) ?: 90
        turn = (sensor + (if (front) screen else 360 - screen)) % 360
        val sizes = about.get(CameraCharacteristics.SCALER_STREAM_CONFIGURATION_MAP)!!.getOutputSizes(ImageFormat.YUV_420_888)
        val size = sizes.filter { it.width >= 320 && it.height >= 240 }.minByOrNull { it.width * it.height } ?: Size(640, 480)
        val pictures = ImageReader.newInstance(size.width, size.height, ImageFormat.YUV_420_888, 3)
        pictures.setOnImageAvailableListener({ it.acquireLatestImage()?.use(::look) }, handler)
        reader = pictures
        val rates = about.get(CameraCharacteristics.CONTROL_AE_AVAILABLE_TARGET_FPS_RANGES).orEmpty().toList()
        manager.openCamera(id, object : CameraDevice.StateCallback() {
            override fun onOpened(camera: CameraDevice) {
                if (closed) return camera.close()
                device = camera
                try {
                    begin(camera, pictures, rates)
                } catch (_: Exception) {
                    failed()
                }
            }

            override fun onDisconnected(camera: CameraDevice) = failed()

            override fun onError(camera: CameraDevice, error: Int) = failed()
        }, handler)
    }

    private fun begin(camera: CameraDevice, pictures: ImageReader, rates: List<Range<Int>>) {
        val all = camera.createCaptureRequest(CameraDevice.TEMPLATE_PREVIEW)
        all.addTarget(pictures.surface)
        // A steady 30 a second. A chest in a dim room may take longer for each picture.
        val rate = rates.filter { it.upper == 30 }
        (if (front) rate.minByOrNull { it.lower } else rate.maxByOrNull { it.lower })
            ?.let { all.set(CaptureRequest.CONTROL_AE_TARGET_FPS_RANGE, it) }
        if (!front) all.set(CaptureRequest.FLASH_MODE, CaptureRequest.FLASH_MODE_TORCH)
        request = all
        @Suppress("DEPRECATION")
        camera.createCaptureSession(listOf(pictures.surface), object : CameraCaptureSession.StateCallback() {
            override fun onConfigured(ready: CameraCaptureSession) {
                session = ready
                again()
            }

            override fun onConfigureFailed(session: CameraCaptureSession) = failed()
        }, handler)
    }

    private fun again() {
        try {
            session?.setRepeatingRequest(request!!.build(), null, handler)
        } catch (_: Exception) {
            failed()
        }
    }

    /** Keeps the exposure as it is, so that the camera does not even out the beat. */
    fun hold(on: Boolean) {
        handler.post {
            request?.set(CaptureRequest.CONTROL_AE_LOCK, on)
            again()
        }
    }

    private fun look(image: Image) {
        val now = image.timestamp
        // Ten a second are enough for breathing.
        if (closed || front && now - last < 90_000_000) return
        last = now
        val (light, blue, red) = image.planes
        val turned = turn % 180 != 0
        val (across, down) = if (front) 48 to 64 else 6 to 8
        val (wide, high) = if (turned) image.height to image.width else image.width to image.height
        val hex = StringBuilder(across * down * 2)
        var sum = 0L
        for (row in 0 until down) for (column in 0 until across) {
            var cell = 0
            var count = 0
            val (top, left) = row * high / down to column * wide / across
            for (y in top until (row + 1) * high / down step 2) for (x in left until (column + 1) * wide / across step 2) {
                val (sx, sy) = when (turn) {
                    90 -> y to wide - 1 - x
                    180 -> wide - 1 - x to high - 1 - y
                    270 -> high - 1 - y to x
                    else -> x to y
                }
                cell += light.buffer.get(sy * light.rowStride + sx * light.pixelStride).toInt() and 0xff
                count++
            }
            sum += (cell * 100L) / count
            val mean = cell / count
            hex.append(DIGITS[mean shr 4]).append(DIGITS[mean and 15])
        }
        val frame = JSONObject()
            .put("t", now / 1e9)
            .put("light", sum / 100.0 / (across * down))
            .put("blue", mean(blue, image))
            .put("red", mean(red, image))
            .put("width", across)
            .put("grid", hex.toString())
        Native.event(JSONObject().put("frame", frame).toString())
    }

    private fun mean(plane: Image.Plane, image: Image): Double {
        var sum = 0L
        var count = 0
        for (y in 0 until image.height / 2 step 4) for (x in 0 until image.width / 2 step 4) {
            sum += plane.buffer.get(y * plane.rowStride + x * plane.pixelStride).toInt() and 0xff
            count++
        }
        return sum.toDouble() / count
    }

    private fun failed() {
        if (!closed) Native.event("{\"frame\":{\"failed\":true}}")
        close()
    }

    fun close() {
        if (closed) return
        closed = true
        handler.post {
            device?.close()
            reader?.close()
            thread.quitSafely()
        }
    }

    private companion object {
        const val DIGITS = "0123456789abcdef"
    }
}
