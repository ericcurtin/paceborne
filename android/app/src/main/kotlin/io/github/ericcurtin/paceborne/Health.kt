// SPDX-License-Identifier: Apache-2.0
package io.github.ericcurtin.paceborne

import android.annotation.SuppressLint
import android.annotation.TargetApi
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.health.connect.HealthConnectException
import android.health.connect.HealthConnectManager
import android.health.connect.InsertRecordsResponse
import android.health.connect.ReadMedicalResourcesInitialRequest
import android.health.connect.ReadMedicalResourcesPageRequest
import android.health.connect.ReadMedicalResourcesResponse
import android.health.connect.ReadRecordsRequestUsingFilters
import android.health.connect.ReadRecordsResponse
import android.health.connect.TimeInstantRangeFilter
import android.health.connect.changelog.ChangeLogTokenRequest
import android.health.connect.changelog.ChangeLogTokenResponse
import android.health.connect.changelog.ChangeLogsRequest
import android.health.connect.changelog.ChangeLogsResponse
import android.health.connect.datatypes.ActiveCaloriesBurnedRecord
import android.health.connect.datatypes.BloodGlucoseRecord
import android.health.connect.datatypes.BloodPressureRecord
import android.health.connect.datatypes.BodyFatRecord
import android.health.connect.datatypes.BodyTemperatureRecord
import android.health.connect.datatypes.CervicalMucusRecord
import android.health.connect.datatypes.Device
import android.health.connect.datatypes.DistanceRecord
import android.health.connect.datatypes.ElevationGainedRecord
import android.health.connect.datatypes.ExerciseRoute
import android.health.connect.datatypes.ExerciseSessionRecord
import android.health.connect.datatypes.FloorsClimbedRecord
import android.health.connect.datatypes.HeartRateRecord
import android.health.connect.datatypes.HeartRateVariabilityRmssdRecord
import android.health.connect.datatypes.HydrationRecord
import android.health.connect.datatypes.InstantRecord
import android.health.connect.datatypes.IntermenstrualBleedingRecord
import android.health.connect.datatypes.IntervalRecord
import android.health.connect.datatypes.MedicalResource
import android.health.connect.datatypes.MenstruationFlowRecord
import android.health.connect.datatypes.Metadata
import android.health.connect.datatypes.NutritionRecord
import android.health.connect.datatypes.OvulationTestRecord
import android.health.connect.datatypes.OxygenSaturationRecord
import android.health.connect.datatypes.Record
import android.health.connect.datatypes.RespiratoryRateRecord
import android.health.connect.datatypes.RestingHeartRateRecord
import android.health.connect.datatypes.SleepSessionRecord
import android.health.connect.datatypes.StepsRecord
import android.health.connect.datatypes.TotalCaloriesBurnedRecord
import android.health.connect.datatypes.Vo2MaxRecord
import android.health.connect.datatypes.WeightRecord
import android.health.connect.datatypes.units.Length
import android.health.connect.datatypes.units.Mass
import android.os.Build
import android.os.OutcomeReceiver
import org.json.JSONArray
import org.json.JSONObject
import java.io.File
import java.time.Duration
import java.time.Instant
import java.util.concurrent.CompletableFuture
import java.util.concurrent.ExecutionException
import java.util.concurrent.Executors
import java.util.concurrent.TimeUnit

/**
 * Reads Health Connect, the store on the phone that trackers, watches, scales and other apps write
 * to. It is part of the system from Android 14 on. Records go to Rust as they are.
 */
object Health {
    private const val PREFIX = "android.permission.health."
    private const val PAGE = 1000

    /** One read at a time. */
    private val worker = Executors.newSingleThreadExecutor { Thread(it, "health").apply { isDaemon = true } }
    private val answers = Executors.newCachedThreadPool { Thread(it, "health-answers").apply { isDaemon = true } }

    /** none: this phone has no Health Connect. */
    fun state(context: Context): String = when {
        Build.VERSION.SDK_INT >= 34 && manager(context) != null -> "ready"
        else -> "none"
    }

    /** Records of clinics are there from Android 16 on. */
    fun keepsRecords(context: Context) = Build.VERSION.SDK_INT >= 36 && manager(context) != null

    fun settings(context: Context): List<Intent> = listOf(
        Intent("android.health.connect.action.MANAGE_HEALTH_PERMISSIONS").putExtra(Intent.EXTRA_PACKAGE_NAME, context.packageName),
        Intent("android.health.connect.action.HEALTH_HOME_SETTINGS"),
    )

    @TargetApi(34)
    private fun manager(context: Context) = context.getSystemService(HealthConnectManager::class.java)

    private fun has(context: Context, name: String) =
        context.checkSelfPermission(PREFIX + name) == PackageManager.PERMISSION_GRANTED

    private class Kind<T : Record>(
        val name: String,
        val permission: String,
        val type: Class<T>,
        val values: (T, JSONObject) -> Unit,
    )

    @SuppressLint("NewApi")
    private fun kinds(): List<Kind<out Record>> = listOf(
        Kind("steps", "READ_STEPS", StepsRecord::class.java) { r, o -> o.put("value", r.count) },
        Kind("distance", "READ_DISTANCE", DistanceRecord::class.java) { r, o -> o.put("value", r.distance.inMeters) },
        Kind("floors", "READ_FLOORS_CLIMBED", FloorsClimbedRecord::class.java) { r, o -> o.put("value", r.floors) },
        Kind("ascent", "READ_ELEVATION_GAINED", ElevationGainedRecord::class.java) { r, o -> o.put("value", r.elevation.inMeters) },
        Kind("energy", "READ_TOTAL_CALORIES_BURNED", TotalCaloriesBurnedRecord::class.java) { r, o -> o.put("value", r.energy.inCalories / 1000) },
        Kind("active-energy", "READ_ACTIVE_CALORIES_BURNED", ActiveCaloriesBurnedRecord::class.java) { r, o -> o.put("value", r.energy.inCalories / 1000) },
        Kind("heart", "READ_HEART_RATE", HeartRateRecord::class.java) { r, o ->
            o.put("samples", JSONArray().apply { r.samples.forEach { put(JSONArray().put(it.time.toEpochMilli()).put(it.beatsPerMinute)) } })
        },
        Kind("resting-heart", "READ_RESTING_HEART_RATE", RestingHeartRateRecord::class.java) { r, o -> o.put("value", r.beatsPerMinute) },
        Kind("hrv", "READ_HEART_RATE_VARIABILITY", HeartRateVariabilityRmssdRecord::class.java) { r, o -> o.put("value", r.heartRateVariabilityMillis) },
        Kind("breathing", "READ_RESPIRATORY_RATE", RespiratoryRateRecord::class.java) { r, o -> o.put("value", r.rate) },
        Kind("oxygen", "READ_OXYGEN_SATURATION", OxygenSaturationRecord::class.java) { r, o -> o.put("value", r.percentage.value) },
        Kind("body-temperature", "READ_BODY_TEMPERATURE", BodyTemperatureRecord::class.java) { r, o -> o.put("value", r.temperature.inCelsius) },
        Kind("vo2max", "READ_VO2_MAX", Vo2MaxRecord::class.java) { r, o -> o.put("value", r.vo2MillilitersPerMinuteKilogram) },
        Kind("weight", "READ_WEIGHT", WeightRecord::class.java) { r, o -> o.put("value", r.weight.inGrams / 1000) },
        Kind("body-fat", "READ_BODY_FAT", BodyFatRecord::class.java) { r, o -> o.put("value", r.percentage.value) },
        Kind("glucose", "READ_BLOOD_GLUCOSE", BloodGlucoseRecord::class.java) { r, o -> o.put("value", r.level.inMillimolesPerLiter) },
        Kind("blood-pressure", "READ_BLOOD_PRESSURE", BloodPressureRecord::class.java) { r, o ->
            o.put("value", r.systolic.inMillimetersOfMercury).put("value2", r.diastolic.inMillimetersOfMercury)
        },
        Kind("water", "READ_HYDRATION", HydrationRecord::class.java) { r, o -> o.put("value", r.volume.inLiters) },
        Kind("food", "READ_NUTRITION", NutritionRecord::class.java) { r, o ->
            r.energy?.let { o.put("value", it.inCalories / 1000) }
            o.put("name", r.mealName ?: "").put("meal", r.mealType)
            r.protein?.let { o.put("protein", it.inGrams) }
            r.totalFat?.let { o.put("fat", it.inGrams) }
            r.totalCarbohydrate?.let { o.put("carbs", it.inGrams) }
            r.saturatedFat?.let { o.put("saturated", it.inGrams) }
            r.sugar?.let { o.put("sugar", it.inGrams) }
            r.dietaryFiber?.let { o.put("fibre", it.inGrams) }
            // A gram of sodium is in 2.5 g of salt, as labels in the EU count it.
            r.sodium?.let { o.put("salt", it.inGrams * 2.5) }
        },
        Kind("bleeding", "READ_MENSTRUATION", MenstruationFlowRecord::class.java) { r, o -> o.put("value", r.flow) },
        Kind("spotting", "READ_INTERMENSTRUAL_BLEEDING", IntermenstrualBleedingRecord::class.java) { _, _ -> },
        Kind("mucus", "READ_CERVICAL_MUCUS", CervicalMucusRecord::class.java) { r, o -> o.put("value", r.appearance) },
        Kind("ovulation", "READ_OVULATION_TEST", OvulationTestRecord::class.java) { r, o -> o.put("value", r.result) },
        Kind("sleep", "READ_SLEEP", SleepSessionRecord::class.java) { r, o ->
            o.put("stages", JSONArray().apply {
                r.stages.forEach { put(JSONArray().put(it.startTime.toEpochMilli()).put(it.endTime.toEpochMilli()).put(it.type)) }
            })
        },
        Kind("exercise", "READ_EXERCISE", ExerciseSessionRecord::class.java) { r, o ->
            o.put("sport", r.exerciseType).put("title", r.title?.toString() ?: "").put("has_route", r.hasRoute())
            r.route?.let { o.put("route", route(it)) }
        },
    ) + if (Build.VERSION.SDK_INT >= 36) listOf(skin(), calm()) else emptyList()

    @TargetApi(36)
    private fun calm() = Kind(
        "calm", "READ_MINDFULNESS", android.health.connect.datatypes.MindfulnessSessionRecord::class.java,
    ) { r, o -> o.put("title", r.title?.toString() ?: "") }

    @TargetApi(36)
    private fun skin() = Kind(
        "skin-temperature", "READ_SKIN_TEMPERATURE", android.health.connect.datatypes.SkinTemperatureRecord::class.java,
    ) { r, o ->
        val all = r.deltas.map { it.delta.inCelsius }
        if (all.isNotEmpty()) o.put("value", all.average())
    }

    @TargetApi(34)
    private fun route(route: ExerciseRoute) = JSONArray().apply {
        route.routeLocations.forEach {
            put(JSONArray().put(it.time.toEpochMilli()).put(it.latitude).put(it.longitude).put(it.altitude?.inMeters ?: JSONObject.NULL))
        }
    }

    /** Starts a read in the background. The screen hears about its end when it waits for it. */
    fun read(context: Context, tell: Boolean, done: (() -> Unit)? = null) {
        if (Build.VERSION.SDK_INT < 34) {
            done?.invoke()
            return
        }
        worker.execute {
            val failed = JSONArray()
            var count = 0
            for (kind in kinds()) {
                if (!has(context, kind.permission)) continue
                try {
                    count += readKind(context, kind)
                } catch (e: Exception) {
                    failed.put(JSONObject().put("kind", kind.name).put("why", (e.cause ?: e).message ?: e.javaClass.simpleName))
                }
            }
            if (tell) {
                val result = JSONObject().put("count", count).put("failed", failed)
                Native.event(JSONObject().put("health_read", result).toString())
            }
            done?.invoke()
        }
    }

    @TargetApi(34)
    private fun <A> wait(start: (OutcomeReceiver<A, HealthConnectException>) -> Unit): A {
        val answer = CompletableFuture<A>()
        start(object : OutcomeReceiver<A, HealthConnectException> {
            override fun onResult(result: A) {
                answer.complete(result)
            }

            override fun onError(error: HealthConnectException) {
                answer.completeExceptionally(error)
            }
        })
        return answer.get(60, TimeUnit.SECONDS)
    }

    @TargetApi(34)
    private fun <T : Record> readKind(context: Context, kind: Kind<T>): Int {
        val manager = manager(context) ?: return 0
        val prefs = context.getSharedPreferences("health", Context.MODE_PRIVATE)
        val key = "token-${kind.name}"
        val history = has(context, "READ_HEALTH_DATA_HISTORY")
        // More history is there after its permission was given, so it is read once more.
        val old = prefs.getString(key, null).takeIf { prefs.getBoolean("$key-history", false) == history }
        if (old != null) {
            try {
                return changes(context, manager, kind, old) { prefs.edit().putString(key, it).apply() }
            } catch (_: ExecutionException) {
                // A token is good for 30 days. After that everything is read again.
            }
        }
        // The token comes first, so that nothing falls between the two reads.
        val token = wait<ChangeLogTokenResponse> {
            manager.getChangeLogToken(ChangeLogTokenRequest.Builder().addRecordType(kind.type).build(), answers, it)
        }.token
        val now = Instant.now()
        var count = 0
        var to = now
        val first = now.minus(Duration.ofDays(if (history) 730 else 29))
        // Newest first, so that today is there at once.
        while (to > first) {
            val from = maxOf(first, to.minus(Duration.ofDays(14)))
            count += range(context, manager, kind, from, to)
            to = from
        }
        prefs.edit().putString(key, token).putBoolean("$key-history", history).apply()
        return count
    }

    @TargetApi(34)
    private fun <T : Record> range(context: Context, manager: HealthConnectManager, kind: Kind<T>, from: Instant, to: Instant): Int {
        var count = 0
        var page = -1L
        do {
            val filter = TimeInstantRangeFilter.Builder().setStartTime(from).setEndTime(to).build()
            val request = ReadRecordsRequestUsingFilters.Builder(kind.type).setTimeRangeFilter(filter).setPageSize(PAGE)
                .apply { if (page != -1L) setPageToken(page) else setAscending(false) }.build()
            val answer = wait<ReadRecordsResponse<T>> { manager.readRecords(request, answers, it) }
            store(context, kind, answer.records, emptyList())
            count += answer.records.size
            page = answer.nextPageToken
        } while (page != -1L)
        return count
    }

    @TargetApi(34)
    private fun <T : Record> changes(
        context: Context, manager: HealthConnectManager, kind: Kind<T>, from: String, keep: (String) -> Unit,
    ): Int {
        var token = from
        var count = 0
        do {
            val answer = wait<ChangeLogsResponse> { manager.getChangeLogs(ChangeLogsRequest.Builder(token).setPageSize(PAGE).build(), answers, it) }
            val records = answer.upsertedRecords.filter { kind.type.isInstance(it) }.map { kind.type.cast(it)!! }
            store(context, kind, records, answer.deletedLogs.map { it.deletedRecordId })
            count += records.size
            token = answer.nextChangesToken
            keep(token)
        } while (answer.hasMorePages())
        return count
    }

    @TargetApi(34)
    private fun <T : Record> store(context: Context, kind: Kind<T>, records: List<T>, deleted: List<String>) {
        if (records.isEmpty() && deleted.isEmpty()) return
        val all = JSONArray()
        for (record in records) {
            val meta = record.metadata
            val app = meta.dataOrigin.packageName ?: ""
            // What Paceborne wrote itself must not come back.
            if (app == context.packageName) continue
            val one = JSONObject().put("id", meta.id).put("app", app).put("device", device(meta.device))
            when (record) {
                is IntervalRecord -> one.put("start", record.startTime.toEpochMilli()).put("end", record.endTime.toEpochMilli())
                    .put("offset", record.startZoneOffset.totalSeconds / 60)
                is InstantRecord -> one.put("start", record.time.toEpochMilli()).put("end", record.time.toEpochMilli())
                    .put("offset", record.zoneOffset.totalSeconds / 60)
            }
            kind.values(record, one)
            all.put(one)
        }
        val json = JSONObject().put("kind", kind.name).put("records", all).put("deleted", JSONArray(deleted))
        if (!Native.health(context.filesDir.path, json.toString())) error("the records could not be stored")
    }

    /**
     * What clinics wrote, each record as it is: JSON after FHIR, one a line. It arrives like a file
     * that somebody chose, so nothing is kept before it was looked at.
     */
    fun records(context: Context) {
        if (Build.VERSION.SDK_INT < 36) return
        worker.execute {
            val event = JSONObject()
            try {
                val dir = File(context.cacheDir, "picked").apply { deleteRecursively(); mkdirs() }
                val file = File(dir, "health-connect.ndjson")
                file.bufferedWriter().use { out ->
                    out.appendLine("{\"resourceType\":\"Bundle\"}")
                    for ((name, type) in medical()) if (has(context, "READ_MEDICAL_DATA_$name")) medical(context, type) { out.appendLine(it) }
                }
                event.put("picked", JSONArray().put(file.path))
            } catch (e: Exception) {
                event.put("records_failed", (e.cause ?: e).message ?: e.javaClass.simpleName)
            }
            Native.event(event.toString())
        }
    }

    @TargetApi(36)
    private fun medical() = listOf(
        "ALLERGIES_INTOLERANCES" to MedicalResource.MEDICAL_RESOURCE_TYPE_ALLERGIES_INTOLERANCES,
        "CONDITIONS" to MedicalResource.MEDICAL_RESOURCE_TYPE_CONDITIONS,
        "LABORATORY_RESULTS" to MedicalResource.MEDICAL_RESOURCE_TYPE_LABORATORY_RESULTS,
        "MEDICATIONS" to MedicalResource.MEDICAL_RESOURCE_TYPE_MEDICATIONS,
        "PROCEDURES" to MedicalResource.MEDICAL_RESOURCE_TYPE_PROCEDURES,
        "VACCINES" to MedicalResource.MEDICAL_RESOURCE_TYPE_VACCINES,
        "VISITS" to MedicalResource.MEDICAL_RESOURCE_TYPE_VISITS,
    )

    @TargetApi(36)
    private fun medical(context: Context, type: Int, each: (String) -> Unit) {
        val manager = manager(context) ?: return
        var page: String? = null
        do {
            val request = page?.let { ReadMedicalResourcesPageRequest.Builder(it).setPageSize(PAGE).build() }
                ?: ReadMedicalResourcesInitialRequest.Builder(type).setPageSize(PAGE).build()
            val answer = wait<ReadMedicalResourcesResponse> { manager.readMedicalResources(request, answers, it) }
            // A line end inside of a text is written as \n in JSON, so the others can go.
            for (one in answer.medicalResources) each(one.fhirResource.data.replace('\n', ' ').replace('\r', ' '))
            page = answer.nextPageToken
        } while (page != null)
    }

    @TargetApi(34)
    private fun device(device: Device?): String =
        listOfNotNull(device?.manufacturer, device?.model).filter { it.isNotBlank() }.joinToString(" ")

    /** Writes one activity that was recorded here, or one weight, when that is switched on. */
    fun write(context: Context, activity: JSONObject) {
        if (Build.VERSION.SDK_INT < 34) return
        worker.execute {
            val result = JSONObject().put("id", activity.getString("id"))
            try {
                insert(context, activity)
            } catch (e: Exception) {
                val why = e.cause ?: e
                result.put("error", why.message ?: why.javaClass.simpleName)
                result.put("again", why is HealthConnectException && why.errorCode != HealthConnectException.ERROR_INVALID_ARGUMENT)
            }
            Native.event(JSONObject().put("health_written", result).toString())
        }
    }

    @TargetApi(34)
    private fun insert(context: Context, activity: JSONObject) {
        val manager = manager(context) ?: return
        val start = Instant.ofEpochMilli(activity.getLong("start"))
        val end = Instant.ofEpochMilli(activity.getLong("end"))
        fun meta(part: String) = Metadata.Builder().setClientRecordId("${activity.getString("id")}-$part").build()
        if (!has(context, if (activity.has("kilograms")) "WRITE_WEIGHT" else "WRITE_EXERCISE")) return
        if (activity.has("kilograms")) {
            val weight = WeightRecord.Builder(meta("weight"), start, Mass.fromGrams(activity.getDouble("kilograms") * 1000)).build()
            wait<InsertRecordsResponse> { manager.insertRecords(listOf<Record>(weight), answers, it) }
            return
        }
        val session = ExerciseSessionRecord.Builder(meta("session"), start, end, activity.getInt("sport"))
            .setTitle(activity.getString("title"))
        val points = activity.optJSONArray("route")
        if (points != null && points.length() > 1 && has(context, "WRITE_EXERCISE_ROUTE")) {
            session.setRoute(ExerciseRoute((0 until points.length()).map {
                val p = points.getJSONArray(it)
                val place = ExerciseRoute.Location.Builder(Instant.ofEpochMilli(p.getLong(0)), p.getDouble(1), p.getDouble(2))
                if (!p.isNull(3)) place.setAltitude(Length.fromMeters(p.getDouble(3)))
                place.build()
            }))
        }
        val records = mutableListOf<Record>(session.build())
        val meters = activity.optDouble("meters", 0.0)
        if (meters > 0 && has(context, "WRITE_DISTANCE")) {
            records += DistanceRecord.Builder(meta("distance"), start, end, Length.fromMeters(meters)).build()
        }
        wait<InsertRecordsResponse> { manager.insertRecords(records, answers, it) }
    }
}
