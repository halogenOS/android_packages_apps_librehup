// SPDX-License-Identifier: GPL-3.0-only
package org.halogenos.librehup

import android.app.PendingIntent
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.hardware.usb.UsbAccessory
import android.hardware.usb.UsbManager
import android.os.ParcelFileDescriptor
import java.io.IOException

private const val ACTION_USB_STATE = "android.hardware.usb.action.USB_STATE"
private const val USB_CONNECTED = "connected"
private const val USB_HOST_CONNECTED = "host_connected"

internal class UsbAccessories(private val context: Context) {
    private val manager = context.getSystemService(UsbManager::class.java)
    private val permissionAction = "${context.packageName}.USB_PERMISSION"
    private val permissionIntent = PendingIntent.getBroadcast(
        context,
        0,
        Intent(permissionAction).setPackage(context.packageName),
        PendingIntent.FLAG_MUTABLE,
    )
    private var refused: UsbAccessory? = null
    private var hostConnected = false
    private var pendingApprovalAccessory: UsbAccessory? = null
    private var handledAttachedAccessory: UsbAccessory? = null

    private val permissionReceiver = object : BroadcastReceiver() {
        override fun onReceive(context: Context, intent: Intent) {
            val accessory = intent.getParcelableExtra(
                UsbManager.EXTRA_ACCESSORY,
                UsbAccessory::class.java,
            ) ?: return
            val pending = pendingApprovalAccessory
            pendingApprovalAccessory = null
            val current = attachedAccessory()
            if (pending == null || accessory != pending || accessory != current) {
                report()
                return
            }
            if (intent.getBooleanExtra(UsbManager.EXTRA_PERMISSION_GRANTED, false) &&
                manager.hasPermission(accessory)
            ) {
                refused = null
                report()
                reporting {
                    NativeEntry.usbVehicleApprovedByUser(
                        accessory.manufacturer,
                        accessory.model,
                        accessory.description,
                        accessory.version,
                        accessory.serial,
                    )
                }
                openDescriptor(accessory)
            } else {
                refused = accessory
                report()
            }
        }
    }

    private val cableReceiver = object : BroadcastReceiver() {
        override fun onReceive(context: Context, intent: Intent) {
            if (intent.action == ACTION_USB_STATE) {
                hostConnected = intent.getBooleanExtra(USB_CONNECTED, false) &&
                    !intent.getBooleanExtra(USB_HOST_CONNECTED, false)
            }
            if (intent.action == UsbManager.ACTION_USB_ACCESSORY_DETACHED) {
                refused = null
                pendingApprovalAccessory = null
                handledAttachedAccessory = null
            }
            report()
        }
    }

    init {
        context.registerReceiver(
            permissionReceiver,
            IntentFilter(permissionAction),
            Context.RECEIVER_NOT_EXPORTED,
        )
        val cable = IntentFilter().apply {
            addAction(ACTION_USB_STATE)
            addAction(UsbManager.ACTION_USB_ACCESSORY_DETACHED)
        }
        context.registerReceiver(cableReceiver, cable, Context.RECEIVER_NOT_EXPORTED)
        report()
    }

    fun attached() {
        val accessory = attachedAccessory() ?: return
        if (handledAttachedAccessory == accessory) {
            report()
            return
        }
        handledAttachedAccessory = accessory
        report()
        reporting {
            NativeEntry.usbVehicleAttached(
                accessory.manufacturer,
                accessory.model,
                accessory.description,
                accessory.version,
                accessory.serial,
                manager.hasPermission(accessory),
            )
        }
    }

    private fun attachedAccessory(): UsbAccessory? = manager.accessoryList?.singleOrNull()

    private fun report() {
        val accessory = attachedAccessory()
        if (accessory == null || accessory != handledAttachedAccessory) {
            handledAttachedAccessory = null
        }
        if (accessory == null || accessory != pendingApprovalAccessory) {
            pendingApprovalAccessory = null
        }
        if (accessory != null) {
            reporting {
                NativeEntry.usbVehiclePresent(
                    accessory.manufacturer,
                    accessory.model,
                    accessory.description,
                    accessory.version,
                    accessory.serial,
                )
            }
        }
        reporting {
            when {
                accessory == null && hostConnected -> NativeEntry.usbHostOnly()
                accessory == null -> NativeEntry.usbDetached()
                manager.hasPermission(accessory) -> NativeEntry.usbVehicleApproved()
                accessory == refused -> NativeEntry.usbVehicleApprovalRefused()
                else -> NativeEntry.usbVehicleNeedsApproval()
            }
        }
    }

    private fun requestApproval() {
        val accessory = attachedAccessory() ?: return report()
        refused = null
        pendingApprovalAccessory = accessory
        manager.requestPermission(accessory, permissionIntent)
    }

    private fun openAttached(
        manufacturer: String,
        model: String,
        description: String?,
        version: String?,
        serial: String?,
    ) {
        val accessory = attachedAccessory() ?: return report()
        if (accessory.manufacturer != manufacturer ||
            accessory.model != model ||
            accessory.description != description ||
            accessory.version != version ||
            accessory.serial != serial
        ) {
            report()
            return
        }
        if (manager.hasPermission(accessory)) openDescriptor(accessory) else report()
    }

    private fun openDescriptor(accessory: UsbAccessory) {
        val descriptor = try {
            manager.openAccessory(accessory)
        } catch (failure: Exception) {
            reporting { NativeEntry.usbAccessoryOpenFailed(failure) }
            return
        }
        if (descriptor == null) {
            reporting { NativeEntry.usbAccessoryUnavailable() }
            return
        }
        val raw = descriptor.detachFd()
        try {
            NativeEntry.usbAccessoryOpened(raw)
        } catch (failure: Throwable) {
            val readopted = ParcelFileDescriptor.adoptFd(raw)
            try {
                readopted.close()
            } catch (close: IOException) {
                failure.addSuppressed(close)
            }
            warn("the native side did not take the USB accessory", failure)
        }
    }

    private inline fun reporting(report: () -> Unit) {
        try {
            report()
        } catch (failure: IllegalStateException) {
            warn("the native side did not take a USB report", failure)
        }
    }

    companion object {
        private fun of(context: Context) =
            (context.applicationContext as LibrehupApplication).usbAccessories

        @JvmStatic
        fun requestApproval(context: Context) =
            context.mainExecutor.execute { of(context).requestApproval() }

        @JvmStatic
        fun openAttached(
            context: Context,
            manufacturer: String,
            model: String,
            description: String?,
            version: String?,
            serial: String?,
        ) = context.mainExecutor.execute {
            of(context).openAttached(manufacturer, model, description, version, serial)
        }
    }
}
