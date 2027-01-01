// SPDX-License-Identifier: Apache-2.0
package io.github.ericcurtin.paceborne

import android.content.Context
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import android.util.Base64
import java.security.KeyStore
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec

/** Small texts that only this app on this phone can read. The key to them stays in the key store. */
object Secret {
    private const val STORE = "AndroidKeyStore"
    private const val KEY = "secrets"
    private const val WAY = "AES/GCM/NoPadding"

    private fun key(): SecretKey {
        val store = KeyStore.getInstance(STORE).apply { load(null) }
        (store.getKey(KEY, null) as? SecretKey)?.let { return it }
        val spec = KeyGenParameterSpec.Builder(KEY, KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT)
            .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
            .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
            .build()
        return KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, STORE).run {
            init(spec)
            generateKey()
        }
    }

    /** Keeps [text] when there is one, and gives what is kept. An empty one is deleted. */
    fun ask(context: Context, name: String, text: String?): String? {
        val kept = context.getSharedPreferences("secrets", Context.MODE_PRIVATE)
        if (text != null && text.isEmpty()) {
            kept.edit().remove(name).commit()
            return null
        }
        return runCatching {
            if (text != null) {
                val cipher = Cipher.getInstance(WAY).apply { init(Cipher.ENCRYPT_MODE, key()) }
                val all = cipher.iv + cipher.doFinal(text.toByteArray())
                kept.edit().putString(name, Base64.encodeToString(all, Base64.NO_WRAP)).commit()
            }
            val all = Base64.decode(kept.getString(name, null) ?: return null, Base64.NO_WRAP)
            val cipher = Cipher.getInstance(WAY).apply { init(Cipher.DECRYPT_MODE, key(), GCMParameterSpec(128, all, 0, 12)) }
            String(cipher.doFinal(all, 12, all.size - 12))
        }.getOrNull()
    }
}
