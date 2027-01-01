// SPDX-License-Identifier: Apache-2.0
package io.github.ericcurtin.paceborne

import android.Manifest
import android.annotation.SuppressLint
import android.app.ActivityManager
import android.app.KeyguardManager
import android.app.LocaleManager
import android.app.NotificationManager
import android.bluetooth.BluetoothManager
import android.bluetooth.le.ScanCallback
import android.bluetooth.le.ScanFilter
import android.bluetooth.le.ScanResult
import android.bluetooth.le.ScanSettings
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.content.res.Configuration
import android.location.LocationManager
import android.net.Uri
import android.os.Build
import android.os.Handler
import android.os.LocaleList
import android.os.Looper
import android.os.ParcelUuid
import android.os.PowerManager
import android.print.PrintAttributes
import android.print.PrintManager
import android.provider.OpenableColumns
import android.provider.Settings
import android.view.WindowManager
import android.webkit.WebView
import android.webkit.WebViewClient
import androidx.activity.OnBackPressedCallback
import androidx.core.content.FileProvider
import androidx.core.view.WindowCompat
import org.json.JSONArray
import org.json.JSONObject
import java.io.File
import java.util.UUID

/** What the screen, which is written in Rust, asks the system for. */
object Bridge {
    @Volatile var activity: MainActivity? = null
    var back: OnBackPressedCallback? = null

    @JvmStatic
    fun call(text: String): String {
        val activity = activity ?: return "{}"
        val ask = JSONObject(text)
        return try {
            answer(activity, ask.getString("do"), ask)
        } catch (e: Exception) {
            JSONObject().put("error", e.message ?: e.javaClass.simpleName)
        }.toString()
    }

    private fun answer(activity: MainActivity, what: String, ask: JSONObject): JSONObject {
        val out = JSONObject()
        when (what) {
            "permissions" -> {
                val names = ask.getJSONArray("names")
                for (i in 0 until names.length()) out.put(names.getString(i), activity.has(names.getString(i)))
            }
            "request" -> {
                val names = ask.getJSONArray("names")
                val all = Array(names.length()) { names.getString(it) }
                activity.runOnUiThread { activity.ask(all) }
            }
            "begin", "resume" -> activity.startForegroundService(TrackService.intent(activity, what))
            "night" -> activity.startForegroundService(NightService.intent(activity, ask.getString("action")))
            "play" -> PlayService.set(activity, ask.optJSONObject("what"))
            "phone" -> phone(activity, out)
            "languages" -> {
                val all = activity.resources.configuration.locales
                out.put("all", JSONArray((0 until all.size()).map { all[it].toLanguageTag() }))
            }
            // Notices, widgets and shortcuts follow too. Older versions show those in the language of the phone.
            "language" -> if (Build.VERSION.SDK_INT >= 33) {
                activity.getSystemService(LocaleManager::class.java).applicationLocales = LocaleList.forLanguageTags(ask.getString("code"))
            }
            "battery" -> open(activity, batteryScreens(activity, ask.optString("which")))
            "app-settings" -> open(activity, listOf(details(activity)))
            "location-settings" -> open(activity, listOf(Intent(Settings.ACTION_LOCATION_SOURCE_SETTINGS)))
            "navigate" -> ask.getString("place").let { place ->
                val screens = listOf("geo:$place?q=$place", "https://www.openstreetmap.org/directions?to=$place")
                open(activity, screens.map { Intent(Intent.ACTION_VIEW, Uri.parse(it)) })
            }
            "browse" -> open(activity, listOf(Intent(Intent.ACTION_VIEW, Uri.parse(ask.getString("address")))))
            "secret" -> out.put("text", Secret.ask(activity, ask.getString("name"), ask.optString("text").takeIf { !ask.isNull("text") }))
            "bluetooth-settings" -> open(activity, listOf(Intent(Settings.ACTION_BLUETOOTH_SETTINGS)))
            "health-settings" -> open(activity, Health.settings(activity))
            "health-state" -> out.put("state", Health.state(activity)).put("records", Health.keepsRecords(activity))
            "health-read" -> Health.read(activity.applicationContext, ask.optBoolean("force"))
            "health-records" -> Health.records(activity.applicationContext)
            "background" -> HealthJob.plan(activity, ask.getBoolean("health"), ask.getBoolean("steps"))
            "steps" -> if (ask.getBoolean("on")) Steps.look(activity) else Steps.stop(activity)
            "health-write" -> Health.write(activity.applicationContext, ask.getJSONObject("activity"))
            "health-apps" -> out.put("apps", healthApps(activity))
            "app-name" -> out.put("name", appName(activity, ask.getString("package")))
            "open-app" -> {
                val intent = activity.packageManager.getLaunchIntentForPackage(ask.getString("package"))
                out.put("opened", intent != null)
                intent?.let { activity.startActivity(it) }
            }
            "share" -> share(activity, ask.getString("name"), ask.getString("type"))
            "print" -> print(activity, ask.getString("name"))
            "share-text" -> {
                val send = Intent(Intent.ACTION_SEND).setType("text/plain").putExtra(Intent.EXTRA_TEXT, ask.getString("text"))
                activity.runOnUiThread { activity.startActivity(Intent.createChooser(send, null)) }
            }
            "save" -> {
                val (name, type) = ask.getString("name") to ask.getString("type")
                activity.runOnUiThread { activity.save(name, type) }
            }
            "photo" -> activity.runOnUiThread { activity.photo() }
            "barcode" -> activity.startActivity(Intent(activity, ScanActivity::class.java))
            "pick" -> activity.runOnUiThread { activity.pick(arrayOf(ask.optString("type", "*/*"))) }
            "meters" -> {
                val devices = ask.getJSONArray("devices")
                activity.runOnUiThread { listened = devices; radio { meters(activity, devices) } }
            }
            "tell" -> {
                val bytes = ask.getJSONArray("bytes")
                meters?.write(ask.getString("address"), ask.getInt("number"), ByteArray(bytes.length()) { bytes.getInt(it).toByte() })
            }
            "symbol" -> {
                val name = ask.optString("name")
                if (name.isNotEmpty()) Symbol.choose(activity, name)
                out.put("name", Symbol.chosen(activity))
            }
            "scan" -> {
                val on = ask.getBoolean("on")
                activity.runOnUiThread { scanning = on; radio { scan(activity, on) } }
            }
            "locate" -> ask.getBoolean("on").let { on -> activity.runOnUiThread { radio { Place.want(activity, on) } } }
            "inside" -> ask.getBoolean("on").let { on -> activity.runOnUiThread { back?.isEnabled = on } }
            "bars" -> bars(ask.getBoolean("dark"))
            "camera" -> {
                camera?.close()
                camera = if (ask.getBoolean("on")) Camera(activity, ask.getBoolean("front")) else null
            }
            "camera-hold" -> camera?.hold(ask.getBoolean("on"))
            "awake" -> activity.runOnUiThread { activity.window.decorView.keepScreenOn = ask.getBoolean("on") }
            "say" -> Speech.say(activity, ask.getString("text"))
            "remind" -> Remind.set(activity.applicationContext, ask.getJSONArray("list"))
            "emergency" -> Emergency.set(activity.applicationContext, ask.optJSONObject("card"))
            "glance" -> Widgets.draw(activity.applicationContext)
            "lock-state" -> out.put("secure", activity.getSystemService(KeyguardManager::class.java).isDeviceSecure)
            "unlock" -> activity.runOnUiThread { activity.unlock() }
            "secure" -> {
                val flag = if (ask.getBoolean("on")) WindowManager.LayoutParams.FLAG_SECURE else 0
                activity.runOnUiThread { activity.window.setFlags(flag, WindowManager.LayoutParams.FLAG_SECURE) }
            }
            // The system deletes the folder of the app, ends its alarms and jobs, and then the app.
            "erase" -> activity.getSystemService(ActivityManager::class.java).clearApplicationUserData()
            "leave" -> activity.runOnUiThread { activity.moveTaskToBack(true) }
            else -> error("unknown request $what")
        }
        return out
    }

    /** Light or dark icons in the status bar. */
    fun bars(dark: Boolean) {
        val activity = activity ?: return
        activity.runOnUiThread {
            val bars = WindowCompat.getInsetsController(activity.window, activity.window.decorView)
            bars.isAppearanceLightStatusBars = !dark
            bars.isAppearanceLightNavigationBars = !dark
        }
    }

    private fun phone(activity: MainActivity, out: JSONObject) {
        val location = activity.getSystemService(LocationManager::class.java)
        val power = activity.getSystemService(PowerManager::class.java)
        val sensors = activity.getSystemService(android.hardware.SensorManager::class.java)
        val bluetooth = activity.getSystemService(BluetoothManager::class.java)
        val dark = activity.resources.configuration.uiMode and Configuration.UI_MODE_NIGHT_MASK
        out.put("maker", Build.MANUFACTURER)
            .put("model", Build.MODEL)
            .put("android", Build.VERSION.SDK_INT)
            .put("version", BuildConfig.VERSION_NAME)
            .put("gps", location.allProviders.contains(LocationManager.GPS_PROVIDER))
            .put("location_on", Build.VERSION.SDK_INT < 28 || location.isLocationEnabled)
            .put("steps", sensors.getDefaultSensor(android.hardware.Sensor.TYPE_STEP_DETECTOR) != null)
            .put("pressure", sensors.getDefaultSensor(android.hardware.Sensor.TYPE_PRESSURE) != null)
            .put("movement", sensors.getDefaultSensor(android.hardware.Sensor.TYPE_ACCELEROMETER) != null)
            .put("light", sensors.getDefaultSensor(android.hardware.Sensor.TYPE_LIGHT) != null)
            .put("microphone", activity.packageManager.hasSystemFeature(PackageManager.FEATURE_MICROPHONE))
            .put("battery_free", power.isIgnoringBatteryOptimizations(activity.packageName))
            .put("notifications", activity.getSystemService(NotificationManager::class.java).areNotificationsEnabled())
            .put("bluetooth", bluetooth?.adapter != null)
            .put("bluetooth_on", bluetooth?.adapter?.isEnabled == true)
            .put("camera", activity.packageManager.hasSystemFeature(PackageManager.FEATURE_CAMERA))
            .put("lamp", activity.packageManager.hasSystemFeature(PackageManager.FEATURE_CAMERA_FLASH))
            .put("front_camera", activity.packageManager.hasSystemFeature(PackageManager.FEATURE_CAMERA_FRONT))
            .put("dark", dark == Configuration.UI_MODE_NIGHT_YES)
    }

    /** The name that the system shows for an app. Null when it is not installed or not visible. */
    private fun appName(context: Context, app: String): String? = try {
        val packages = context.packageManager
        packages.getApplicationLabel(packages.getApplicationInfo(app, 0)).toString()
    } catch (_: PackageManager.NameNotFoundException) {
        null
    }

    /** Installed apps that ask for the right to write to Health Connect and have a screen to open. */
    private fun healthApps(context: Context): JSONArray {
        val packages = context.packageManager
        val explain = listOf(
            Intent("androidx.health.ACTION_SHOW_PERMISSIONS_RATIONALE"),
            Intent("android.intent.action.VIEW_PERMISSION_USAGE").addCategory("android.intent.category.HEALTH_PERMISSIONS"),
        )
        val names = explain.flatMap { packages.queryIntentActivities(it, 0) }.map { it.activityInfo.packageName }
        val found = names.distinct().filter { it != context.packageName && mayWrite(packages, it) }
            .mapNotNull { app -> appName(context, app)?.let { app to it } }
            .sortedBy { it.second.lowercase() }
        val out = JSONArray()
        for ((app, name) in found) out.put(JSONObject().put("package", app).put("name", name))
        return out
    }

    private fun mayWrite(packages: PackageManager, app: String): Boolean {
        if (packages.getLaunchIntentForPackage(app) == null) return false
        val asked = try {
            packages.getPackageInfo(app, PackageManager.GET_PERMISSIONS).requestedPermissions
        } catch (_: PackageManager.NameNotFoundException) {
            null
        }
        return asked.orEmpty().any { it.startsWith("android.permission.health.WRITE_") }
    }

    private fun details(context: Context) =
        Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS, Uri.parse("package:${context.packageName}"))

    /** The makers hide these screens in different places. The first that exists is opened. */
    @SuppressLint("BatteryLife")
    private fun batteryScreens(context: Context, which: String): List<Intent> {
        fun screen(app: String, name: String) = Intent().setComponent(ComponentName(app, name))
        return when (which) {
            "autostart" -> listOf(
                screen("com.miui.securitycenter", "com.miui.permcenter.autostart.AutoStartManagementActivity"),
                screen("com.huawei.systemmanager", "com.huawei.systemmanager.startupmgr.ui.StartupNormalAppListActivity"),
                screen("com.coloros.safecenter", "com.coloros.safecenter.permission.startup.StartupAppListActivity"),
                screen("com.vivo.permissionmanager", "com.vivo.permissionmanager.activity.BgStartUpManagerActivity"),
                screen("com.samsung.android.lool", "com.samsung.android.sm.battery.ui.BatteryActivity"),
                details(context),
            )
            "saver" -> listOf(
                Intent().setComponent(ComponentName("com.miui.powerkeeper", "com.miui.powerkeeper.ui.HiddenAppsConfigActivity"))
                    .putExtra("package_name", context.packageName).putExtra("package_label", "Paceborne"),
                details(context),
            )
            else -> listOf(
                Intent(Settings.ACTION_REQUEST_IGNORE_BATTERY_OPTIMIZATIONS, Uri.parse("package:${context.packageName}")),
                Intent(Settings.ACTION_IGNORE_BATTERY_OPTIMIZATION_SETTINGS),
                details(context),
            )
        }
    }

    private fun open(activity: MainActivity, screens: List<Intent>) {
        activity.runOnUiThread {
            for (intent in screens) {
                try {
                    activity.startActivity(intent)
                    return@runOnUiThread
                } catch (_: Exception) {
                    // Not on this phone; the next one is tried.
                }
            }
        }
    }

    /** The file lies in the share folder of the cache already. */
    private fun share(activity: MainActivity, name: String, type: String) {
        val file = File(File(activity.cacheDir, "share"), name)
        val uri = FileProvider.getUriForFile(activity, "${activity.packageName}.files", file)
        val send = Intent(Intent.ACTION_SEND).setType(type).putExtra(Intent.EXTRA_STREAM, uri)
            .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
        // Calendars take a file that is opened, and not one that is shared.
        val view = Intent(Intent.ACTION_VIEW).setDataAndType(uri, type).addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
        open(activity, listOfNotNull(view.takeIf { type == "text/calendar" }, Intent.createChooser(send, null)))
    }

    /** The page stays here until the print window of the system has read it. */
    private var paper: WebView? = null

    private fun print(activity: MainActivity, name: String) = activity.runOnUiThread {
        val page = WebView(activity)
        page.webViewClient = object : WebViewClient() {
            override fun onPageFinished(view: WebView, url: String) {
                val title = name.substringBeforeLast('.')
                activity.getSystemService(PrintManager::class.java)
                    .print(title, view.createPrintDocumentAdapter(title), PrintAttributes.Builder().build())
                paper = null
            }
        }
        page.loadDataWithBaseURL(null, File(File(activity.cacheDir, "share"), name).readText(), "text/html", "utf-8", null)
        paper = page
    }

    /** Copies a file of the share folder to the place that was chosen. */
    fun save(context: Context, name: String, to: Uri) {
        Thread {
            val saved = try {
                val out = context.contentResolver.openOutputStream(to, "wt") ?: error("no such place")
                out.use { File(File(context.cacheDir, "share"), name).inputStream().use { from -> from.copyTo(it) } }
                true
            } catch (_: Exception) {
                false
            }
            Native.event(JSONObject().put("saved", saved).toString())
        }.start()
    }

    /** Copies picked files to the cache, where Rust reads them. */
    fun picked(context: Context, uris: List<Uri>) {
        Thread {
            val dir = File(context.cacheDir, "picked").apply { deleteRecursively(); mkdirs() }
            val files = JSONArray()
            for ((i, uri) in uris.withIndex()) {
                try {
                    val name = context.contentResolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)
                        ?.use { if (it.moveToFirst()) it.getString(0) else null } ?: "file"
                    val to = File(File(dir, "$i").apply { mkdirs() }, name.replace('/', '_'))
                    context.contentResolver.openInputStream(uri)?.use { from -> to.outputStream().use { from.copyTo(it) } }
                    files.put(to.path)
                } catch (_: Exception) {
                    files.put(JSONObject.NULL)
                }
            }
            Native.event(JSONObject().put("picked", files).toString())
        }.start()
    }

    private val found = object : ScanCallback() {
        @SuppressLint("MissingPermission")
        override fun onScanResult(callbackType: Int, result: ScanResult) {
            val services = JSONArray()
            result.scanRecord?.serviceUuids?.forEach { services.put((it.uuid.mostSignificantBits ushr 32).toInt()) }
            val device = JSONObject()
                .put("address", result.device.address)
                .put("name", result.scanRecord?.deviceName ?: result.device.name ?: "")
                .put("signal", result.rssi)
                .put("services", services)
            Native.event(JSONObject().put("device", device).toString())
        }

        override fun onScanFailed(errorCode: Int) {
            Native.event(JSONObject().put("scan_failed", errorCode).toString())
        }
    }

    private var camera: Camera? = null

    /** What the open page wants. It rests while the app is not in front, without a radio in use. */
    private var scanning = false
    private var listened = JSONArray()

    /** The app came to the front or left it. */
    fun front(activity: MainActivity, front: Boolean) {
        radio { Place.front(activity, front) }
        if (scanning) radio { scan(activity, front) }
        if (listened.length() > 0) radio { meters(activity, if (front) listened else JSONArray()) }
    }

    /** A permission can be taken away at any moment. */
    private fun radio(work: () -> Unit) = try {
        work()
    } catch (_: SecurityException) {
        // The page says what is missing.
    }

    private var meters: Sensors? = null

    /** Listens to scales, cuffs and meters until it is called with none. */
    private fun meters(activity: MainActivity, devices: JSONArray) {
        meters?.close()
        meters = null
        if (devices.length() == 0 || Build.VERSION.SDK_INT >= 31 && !activity.has(Manifest.permission.BLUETOOTH_CONNECT)) return
        val out = object : Sensors.Out {
            override fun state(address: String, name: String, state: Int) {
                val meter = JSONObject().put("address", address).put("state", state)
                Native.event(JSONObject().put("meter", meter).toString())
            }

            override fun value(address: String, number: Int, bytes: ByteArray) {
                val list = JSONArray()
                bytes.forEach { list.put(it.toInt() and 0xff) }
                val sent = JSONObject().put("address", address).put("number", number).put("bytes", list)
                Native.event(JSONObject().put("sent", sent).toString())
            }
        }
        meters = Sensors(activity.applicationContext, Handler(Looper.getMainLooper()), out).also { all ->
            for (i in 0 until devices.length()) {
                val device = devices.getJSONObject(i)
                all.connect(device.getString("address"), device.optString("name"))
            }
        }
    }

    @SuppressLint("MissingPermission")
    private fun scan(activity: MainActivity, on: Boolean) {
        if (Build.VERSION.SDK_INT >= 31 && !activity.has(Manifest.permission.BLUETOOTH_SCAN)) return
        val scanner = activity.getSystemService(BluetoothManager::class.java)?.adapter?.bluetoothLeScanner ?: return
        scanner.stopScan(found)
        if (!on) return
        val filters = Sensors.SERVICES.map {
            ScanFilter.Builder().setServiceUuid(ParcelUuid(Sensors.uuid(it))).build()
        }
        scanner.startScan(filters, ScanSettings.Builder().setScanMode(ScanSettings.SCAN_MODE_LOW_LATENCY).build(), found)
    }
}
