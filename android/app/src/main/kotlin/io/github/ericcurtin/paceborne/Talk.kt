// SPDX-License-Identifier: Apache-2.0
package io.github.ericcurtin.paceborne

import android.content.Context
import android.os.Bundle
import android.speech.tts.TextToSpeech
import android.speech.tts.UtteranceProgressListener
import android.speech.tts.Voice
import org.json.JSONArray
import java.io.File
import java.util.Locale

/** Has the phone's own voice speak lines that nobody recorded, into files that Rust mixes. */
class Talk(context: Context, private val dir: File, private val lines: JSONArray) {
    private var engine: TextToSpeech? = null

    init {
        dir.deleteRecursively()
        if (lines.length() > 0 && dir.mkdirs()) {
            engine = TextToSpeech(context) { state -> if (state == TextToSpeech.SUCCESS) speak() }
        }
    }

    private fun speak() {
        val engine = engine ?: return
        engine.setLanguage(Locale.UK)
        engine.setOnUtteranceProgressListener(object : UtteranceProgressListener() {
            override fun onStart(id: String) = Unit

            // Under its real name only when it is whole.
            override fun onDone(id: String) {
                File(dir, "$id.part").renameTo(File(dir, "$id.wav"))
            }

            @Deprecated("The other form calls it")
            override fun onError(id: String) = Unit
        })
        // Only voices that work without a network: what is said stays on the phone.
        val voice: Voice? = try {
            engine.voices.orEmpty().filter {
                it.locale.language == "en" && !it.isNetworkConnectionRequired &&
                    TextToSpeech.Engine.KEY_FEATURE_NOT_INSTALLED !in it.features
            }.minByOrNull { it.name }
        } catch (_: RuntimeException) {
            null
        }
        if (voice != null) engine.setVoice(voice)
        engine.setSpeechRate(1.05f)
        for (i in 0 until lines.length()) {
            val line = lines.getJSONObject(i)
            val clip = line.getString("clip")
            engine.synthesizeToFile(line.getString("text"), Bundle(), File(dir, "$clip.part"), clip)
        }
    }

    fun close() {
        engine?.shutdown()
        engine = null
        dir.deleteRecursively()
    }
}
