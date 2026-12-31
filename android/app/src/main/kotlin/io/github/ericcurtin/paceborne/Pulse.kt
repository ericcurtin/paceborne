// SPDX-License-Identifier: Apache-2.0
package io.github.ericcurtin.paceborne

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
import android.content.Context
import android.os.Build
import android.os.Handler
import android.os.ParcelUuid
import java.util.UUID

/** The phone as a heart-rate strap, so that a gym machine shows the pulse of the recording. */
@SuppressLint("MissingPermission")
class Pulse(private val context: Context, private val handler: Handler) {
    private val manager = context.getSystemService(BluetoothManager::class.java)
    private val heard = mutableSetOf<BluetoothDevice>()
    private var server: BluetoothGattServer? = null
    private val beats = BluetoothGattCharacteristic(BEATS, BluetoothGattCharacteristic.PROPERTY_NOTIFY, 0).apply {
        addDescriptor(
            BluetoothGattDescriptor(SWITCH, BluetoothGattDescriptor.PERMISSION_READ or BluetoothGattDescriptor.PERMISSION_WRITE),
        )
    }

    fun open() = safely {
        if (manager?.adapter?.isEnabled != true) return@safely
        server = manager.openGattServer(context, callback) ?: return@safely
        val service = BluetoothGattService(HEART, BluetoothGattService.SERVICE_TYPE_PRIMARY)
        service.addCharacteristic(beats)
        server?.addService(service)
    }

    fun close() = safely {
        manager?.adapter?.bluetoothLeAdvertiser?.stopAdvertising(shown)
        server?.close()
        server = null
        heard.clear()
    }

    /** Null: no source tells a heart rate now. */
    fun send(bpm: Int?) = safely {
        val server = server ?: return@safely
        val bytes = if (bpm == null) byteArrayOf(4, 0) else byteArrayOf(6, bpm.toByte())
        for (device in heard) {
            if (Build.VERSION.SDK_INT >= 33) {
                server.notifyCharacteristicChanged(device, beats, false, bytes)
            } else {
                @Suppress("DEPRECATION")
                beats.value = bytes
                @Suppress("DEPRECATION")
                server.notifyCharacteristicChanged(device, beats, false)
            }
        }
    }

    // The permission can be taken away and Bluetooth switched off at any time. The recording goes on.
    private fun safely(what: () -> Unit) = try {
        what()
    } catch (_: SecurityException) {
    } catch (_: IllegalStateException) {
    }

    private fun show(named: Boolean) = safely {
        val settings = AdvertiseSettings.Builder()
            .setAdvertiseMode(AdvertiseSettings.ADVERTISE_MODE_BALANCED)
            .setConnectable(true)
            .build()
        val data = AdvertiseData.Builder().addServiceUuid(ParcelUuid(HEART)).build()
        val name = AdvertiseData.Builder().setIncludeDeviceName(named).build()
        manager?.adapter?.bluetoothLeAdvertiser?.startAdvertising(settings, data, name, shown)
    }

    private val shown: AdvertiseCallback = object : AdvertiseCallback() {
        override fun onStartFailure(errorCode: Int) {
            // The name of the phone is too long.
            if (errorCode == ADVERTISE_FAILED_DATA_TOO_LARGE) handler.post { if (server != null) show(false) }
        }
    }

    private val callback = object : BluetoothGattServerCallback() {
        override fun onServiceAdded(status: Int, service: BluetoothGattService) {
            handler.post { show(true) }
        }

        override fun onConnectionStateChange(device: BluetoothDevice, status: Int, newState: Int) {
            if (newState == BluetoothProfile.STATE_DISCONNECTED) handler.post { heard -= device }
        }

        override fun onDescriptorWriteRequest(
            device: BluetoothDevice, id: Int, descriptor: BluetoothGattDescriptor,
            prepared: Boolean, response: Boolean, offset: Int, value: ByteArray,
        ) {
            handler.post {
                if (value.firstOrNull()?.toInt() == 0) heard -= device else heard += device
                if (response) safely { server?.sendResponse(device, id, BluetoothGatt.GATT_SUCCESS, offset, value) }
            }
        }

        override fun onDescriptorReadRequest(device: BluetoothDevice, id: Int, offset: Int, descriptor: BluetoothGattDescriptor) {
            handler.post {
                val value = byteArrayOf(if (device in heard) 1 else 0, 0)
                safely { server?.sendResponse(device, id, BluetoothGatt.GATT_SUCCESS, offset, value.drop(offset).toByteArray()) }
            }
        }
    }

    private companion object {
        val HEART: UUID = UUID.fromString("0000180d-0000-1000-8000-00805f9b34fb")
        val BEATS: UUID = UUID.fromString("00002a37-0000-1000-8000-00805f9b34fb")
        val SWITCH: UUID = UUID.fromString("00002902-0000-1000-8000-00805f9b34fb")
    }
}
