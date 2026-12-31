// SPDX-License-Identifier: Apache-2.0
package io.github.ericcurtin.paceborne.watch

import android.annotation.SuppressLint
import android.bluetooth.BluetoothDevice
import android.bluetooth.BluetoothGatt
import android.bluetooth.BluetoothGattCharacteristic
import android.bluetooth.BluetoothGattDescriptor
import android.bluetooth.BluetoothGattServer
import android.bluetooth.BluetoothGattServerCallback
import android.bluetooth.BluetoothGattService
import android.bluetooth.BluetoothManager
import android.bluetooth.BluetoothProfile
import android.bluetooth.le.AdvertiseCallback
import android.bluetooth.le.AdvertiseData
import android.bluetooth.le.AdvertiseSettings
import android.bluetooth.le.BluetoothLeAdvertiser
import android.content.Context
import android.os.Build
import android.os.Handler
import android.os.Looper
import android.os.ParcelUuid
import java.util.UUID

/**
 * The watch as a Bluetooth sensor: the standard heart-rate service, and a service of our own for the
 * buttons and for what the phone shows here. Everything needs a paired phone.
 */
@SuppressLint("MissingPermission")
class Link(private val context: Context, private val out: Out) {
    interface Out {
        fun told(text: String)
        fun gone()
        fun trouble(text: String)
    }

    private val main = Handler(Looper.getMainLooper())
    private val manager = context.getSystemService(BluetoothManager::class.java)
    private var server: BluetoothGattServer? = null
    private var advertiser: BluetoothLeAdvertiser? = null
    private val beats = characteristic(BEATS, BluetoothGattCharacteristic.PROPERTY_NOTIFY, 0)
    private val wish = characteristic(WISH, BluetoothGattCharacteristic.PROPERTY_NOTIFY, 0)
    private val tell = characteristic(
        TELL, BluetoothGattCharacteristic.PROPERTY_WRITE, BluetoothGattCharacteristic.PERMISSION_WRITE_ENCRYPTED,
    )
    private val waiting = ArrayDeque<BluetoothGattService>()
    /** Who listens to what. */
    private val heard = mutableMapOf<BluetoothDevice, MutableSet<UUID>>()
    private val parts = mutableMapOf<BluetoothDevice, ByteArray>()

    fun open() {
        val adapter = manager?.adapter
        if (adapter == null || !adapter.isEnabled) return out.trouble("Switch Bluetooth on")
        advertiser = adapter.bluetoothLeAdvertiser ?: return out.trouble("This watch cannot be found by phones")
        server = manager.openGattServer(context, callback) ?: return out.trouble("Bluetooth does not answer")
        waiting += service(HEART, beats)
        waiting += service(OWN, tell, wish)
        next()
    }

    fun close() {
        try {
            advertiser?.stopAdvertising(shown)
            server?.close()
        } catch (_: SecurityException) {
            // The permission was taken away.
        } catch (_: IllegalStateException) {
            // Bluetooth was switched off.
        }
        advertiser = null
        server = null
    }

    /** Null: the watch does not touch the skin. */
    fun beat(bpm: Int?) = send(beats, if (bpm == null) byteArrayOf(4, 0) else byteArrayOf(6, bpm.toByte()))

    fun wish(which: Int) = send(wish, byteArrayOf(which.toByte()))

    private fun send(what: BluetoothGattCharacteristic, bytes: ByteArray) {
        val server = server ?: return
        for ((device, all) in heard) {
            if (what.uuid !in all) continue
            if (Build.VERSION.SDK_INT >= 33) {
                server.notifyCharacteristicChanged(device, what, false, bytes)
            } else {
                @Suppress("DEPRECATION")
                what.value = bytes
                @Suppress("DEPRECATION")
                server.notifyCharacteristicChanged(device, what, false)
            }
        }
    }

    // One service at a time, and only then the phones may look.
    private fun next() {
        val service = waiting.removeFirstOrNull()
        if (service != null) server?.addService(service) else show(true)
    }

    private fun show(named: Boolean) {
        val settings = AdvertiseSettings.Builder()
            .setAdvertiseMode(AdvertiseSettings.ADVERTISE_MODE_LOW_LATENCY)
            .setConnectable(true)
            .build()
        val data = AdvertiseData.Builder().addServiceUuid(ParcelUuid(HEART)).build()
        val name = AdvertiseData.Builder().setIncludeDeviceName(named).build()
        advertiser?.startAdvertising(settings, data, name, shown)
    }

    private var isShort = false
    private val shown = object : AdvertiseCallback() {
        override fun onStartFailure(errorCode: Int) {
            main.post {
                if (errorCode == ADVERTISE_FAILED_DATA_TOO_LARGE && !isShort) {
                    // The name of the watch is too long.
                    isShort = true
                    show(false)
                } else if (errorCode != ADVERTISE_FAILED_ALREADY_STARTED) {
                    out.trouble("Phones cannot find this watch now ($errorCode)")
                }
            }
        }
    }

    private val callback = object : BluetoothGattServerCallback() {
        override fun onServiceAdded(status: Int, service: BluetoothGattService) {
            main.post { next() }
        }

        override fun onConnectionStateChange(device: BluetoothDevice, status: Int, newState: Int) {
            if (newState != BluetoothProfile.STATE_DISCONNECTED) return
            main.post {
                parts -= device
                if (heard.remove(device) != null && heard.isEmpty()) out.gone()
            }
        }

        override fun onDescriptorWriteRequest(
            device: BluetoothDevice, id: Int, descriptor: BluetoothGattDescriptor,
            prepared: Boolean, response: Boolean, offset: Int, value: ByteArray,
        ) {
            main.post {
                if (response) server?.sendResponse(device, id, BluetoothGatt.GATT_SUCCESS, offset, value)
                val what = descriptor.characteristic.uuid
                if (value.firstOrNull()?.toInt() == 0) {
                    heard[device]?.remove(what)
                } else {
                    heard.getOrPut(device) { mutableSetOf() } += what
                    if (what == WISH) wish(HELLO)
                }
            }
        }

        override fun onDescriptorReadRequest(device: BluetoothDevice, id: Int, offset: Int, descriptor: BluetoothGattDescriptor) {
            main.post {
                val on = descriptor.characteristic.uuid in heard[device].orEmpty()
                val value = byteArrayOf(if (on) 1 else 0, 0)
                server?.sendResponse(device, id, BluetoothGatt.GATT_SUCCESS, offset, value.drop(offset).toByteArray())
            }
        }

        override fun onCharacteristicWriteRequest(
            device: BluetoothDevice, id: Int, characteristic: BluetoothGattCharacteristic,
            prepared: Boolean, response: Boolean, offset: Int, value: ByteArray,
        ) {
            main.post {
                if (response) server?.sendResponse(device, id, BluetoothGatt.GATT_SUCCESS, offset, value)
                when {
                    characteristic.uuid != TELL -> {}
                    !prepared -> out.told(value.decodeToString())
                    // A long message in small packets comes in parts.
                    else -> {
                        val before = parts[device] ?: ByteArray(0)
                        if (offset == before.size && offset + value.size <= 512) parts[device] = before + value
                    }
                }
            }
        }

        override fun onExecuteWrite(device: BluetoothDevice, id: Int, execute: Boolean) {
            main.post {
                server?.sendResponse(device, id, BluetoothGatt.GATT_SUCCESS, 0, null)
                val all = parts.remove(device)
                if (execute && all != null) out.told(all.decodeToString())
            }
        }
    }

    companion object {
        /** The wishes, as the phone knows them. */
        const val HELLO = 0
        const val START = 1
        const val PAUSE = 2
        const val RESUME = 3
        const val LAP = 4
        const val FINISH = 5
        const val SHOW = 6

        private val HEART = UUID.fromString("0000180d-0000-1000-8000-00805f9b34fb")
        private val BEATS = UUID.fromString("00002a37-0000-1000-8000-00805f9b34fb")
        private val SWITCH = UUID.fromString("00002902-0000-1000-8000-00805f9b34fb")
        private val OWN = UUID.fromString("0000fa50-7d1c-4b8e-9c55-61d2b0c4a7e3")
        private val TELL = UUID.fromString("0000fa51-7d1c-4b8e-9c55-61d2b0c4a7e3")
        private val WISH = UUID.fromString("0000fa52-7d1c-4b8e-9c55-61d2b0c4a7e3")

        private fun characteristic(uuid: UUID, properties: Int, permissions: Int): BluetoothGattCharacteristic {
            val made = BluetoothGattCharacteristic(uuid, properties, permissions)
            if (properties and BluetoothGattCharacteristic.PROPERTY_NOTIFY != 0) {
                // The phone has to be paired before it hears anything.
                val locked = BluetoothGattDescriptor.PERMISSION_READ or BluetoothGattDescriptor.PERMISSION_WRITE_ENCRYPTED
                made.addDescriptor(BluetoothGattDescriptor(SWITCH, locked))
            }
            return made
        }

        private fun service(uuid: UUID, vararg all: BluetoothGattCharacteristic) =
            BluetoothGattService(uuid, BluetoothGattService.SERVICE_TYPE_PRIMARY).apply { all.forEach { addCharacteristic(it) } }
    }
}
