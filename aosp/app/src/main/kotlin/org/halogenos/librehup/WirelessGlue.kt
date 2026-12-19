// SPDX-License-Identifier: GPL-3.0-only
package org.halogenos.librehup

import android.Manifest
import android.bluetooth.BluetoothAdapter
import android.bluetooth.BluetoothManager
import android.bluetooth.BluetoothServerSocket
import android.bluetooth.BluetoothSocket
import android.content.Context
import android.content.pm.PackageManager
import android.net.ConnectivityManager
import android.net.Network
import android.net.NetworkCapabilities
import android.net.NetworkRequest
import android.net.wifi.WifiNetworkSpecifier
import android.os.ParcelFileDescriptor
import java.io.Closeable
import java.io.FileInputStream
import java.io.FileOutputStream
import java.io.IOException
import java.io.InputStream
import java.io.OutputStream
import java.net.InetAddress
import java.util.UUID
import java.util.concurrent.CompletableFuture
import java.util.concurrent.ExecutionException
import java.util.concurrent.ScheduledExecutorService
import java.util.concurrent.ScheduledFuture
import java.util.concurrent.ScheduledThreadPoolExecutor
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicBoolean

internal object WirelessGlue {
    private const val SERVICE_NAME = "librehup"

    @JvmStatic
    fun bondState(context: Context, address: String): Int =
        context.bluetoothAdapter().getRemoteDevice(address).bondState

    @JvmStatic
    fun dialBridge(
        context: Context,
        address: String,
        serviceMost: Long,
        serviceLeast: Long,
        bridgeFd: Int,
        inboundBufferSize: Int,
        outboundBufferSize: Int,
    ): BluetoothBridge = bridgeOver(bridgeFd, inboundBufferSize, outboundBufferSize) {
        val device = context.bluetoothAdapter().getRemoteDevice(address)
        RfcommDial(device.createRfcommSocketToServiceRecord(UUID(serviceMost, serviceLeast)))
    }

    @JvmStatic
    fun listenBridge(
        context: Context,
        address: String,
        serviceMost: Long,
        serviceLeast: Long,
        bridgeFd: Int,
        inboundBufferSize: Int,
        outboundBufferSize: Int,
    ): BluetoothBridge = bridgeOver(bridgeFd, inboundBufferSize, outboundBufferSize) {
        val server = PersistentRfcommServers.acquire(context, UUID(serviceMost, serviceLeast))
        RfcommListen(server, address)
    }

    @JvmStatic
    fun closeListenServers() {
        PersistentRfcommServers.closeAll()
    }

    @JvmStatic
    fun requestWifi(context: Context, specifier: WifiNetworkSpecifier): WifiLease {
        val request = NetworkRequest.Builder()
            .addTransportType(NetworkCapabilities.TRANSPORT_WIFI)
            .removeCapability(NetworkCapabilities.NET_CAPABILITY_INTERNET)
            .setNetworkSpecifier(specifier)
            .build()
        return VehicleWifiRequests.lease(context, request)
    }

    private inline fun bridgeOver(
        bridgeFd: Int,
        inboundBufferSize: Int,
        outboundBufferSize: Int,
        opening: () -> RfcommOpening,
    ): BluetoothBridge {
        val bridge = ParcelFileDescriptor.adoptFd(bridgeFd)
        try {
            return BluetoothBridge(
                opening = opening(),
                bridge = bridge,
                inboundBufferSize = inboundBufferSize,
                outboundBufferSize = outboundBufferSize,
            )
        } catch (failure: Throwable) {
            try {
                bridge.close()
            } catch (close: IOException) {
                failure.addSuppressed(close)
            }
            throw failure
        }
    }

    internal fun Context.bluetoothAdapter(): BluetoothAdapter =
        getSystemService(BluetoothManager::class.java).adapter ?: throw BluetoothMissingException()

    internal fun openServerSocket(context: Context, service: UUID): BluetoothServerSocket =
        context.bluetoothAdapter().listenUsingRfcommWithServiceRecord(SERVICE_NAME, service)
}

internal object PersistentRfcommServers {
    private const val PENDING_ACCEPTED_TTL_MILLIS = 5_000L

    private val servers = HashMap<UUID, PersistentRfcommServer>()
    private var generation = 0L
    private val expiryScheduler: ScheduledExecutorService =
        ScheduledThreadPoolExecutor(1) { task ->
            Thread(task, "rfcomm-listen-expiry").apply { isDaemon = true }
        }.apply {
            removeOnCancelPolicy = true
        }

    internal val pendingAcceptedTtlNanos: Long =
        TimeUnit.MILLISECONDS.toNanos(PENDING_ACCEPTED_TTL_MILLIS)

    internal fun schedulePendingExpiry(task: Runnable): ScheduledFuture<*> =
        expiryScheduler.schedule(task, PENDING_ACCEPTED_TTL_MILLIS, TimeUnit.MILLISECONDS)

    fun acquire(context: Context, service: UUID): PersistentRfcommServer {
        val startedGeneration = synchronized(this) {
            val existing = servers[service]
            if (existing != null && existing.isAlive()) return existing
            generation
        }
        val socket = WirelessGlue.openServerSocket(context, service)
        var created: PersistentRfcommServer? = null
        val winner = synchronized(this) {
            if (generation != startedGeneration) {
                null
            } else {
                val existing = servers[service]
                if (existing != null && existing.isAlive()) {
                    existing
                } else {
                    PersistentRfcommServer(service, socket).also {
                        servers[service] = it
                        created = it
                    }
                }
            }
        }
        if (winner == null) {
            closeQuietly(socket)
            throw BridgeClosedException()
        }
        if (created != null) {
            created.start()
        } else {
            closeQuietly(socket)
        }
        return winner
    }

    @Synchronized
    fun forget(service: UUID, server: PersistentRfcommServer) {
        if (servers[service] === server) servers.remove(service)
    }

    fun closeAll() {
        val toClose = synchronized(this) {
            generation += 1
            val active = servers.values.toList()
            servers.clear()
            active
        }
        toClose.forEach(PersistentRfcommServer::close)
    }

    private fun closeQuietly(closeable: Closeable) {
        try {
            closeable.close()
        } catch (_: IOException) {
        }
    }
}

internal class PersistentRfcommServer(
    private val service: UUID,
    private val server: BluetoothServerSocket,
) : Closeable {
    private data class PendingWaiter(
        val vehicle: String,
        val socket: CompletableFuture<BluetoothSocket>,
    )

    private class QueuedSocket(
        val socket: BluetoothSocket,
        val expiresAtNanos: Long,
        var expiry: ScheduledFuture<*>? = null,
    )

    @Volatile
    private var closed = false

    private var started = false
    private var waiter: PendingWaiter? = null
    private var lastVehicle: String? = null
    private var pendingAccepted: QueuedSocket? = null

    fun start() {
        synchronized(this) {
            if (closed || started) return
            started = true
        }
        Thread(::acceptLoop, "rfcomm-listen").apply {
            isDaemon = true
            start()
        }
    }

    fun isAlive(): Boolean = !closed

    fun awaitVehicle(vehicle: String, future: CompletableFuture<BluetoothSocket>) {
        val superseded: PendingWaiter?
        val alreadyClosed: Boolean
        val immediate: BluetoothSocket?
        val stalePending: BluetoothSocket?
        val cancelledExpiry: ScheduledFuture<*>?
        synchronized(this) {
            if (future.isDone) return
            alreadyClosed = closed
            if (alreadyClosed) {
                superseded = null
                immediate = null
                stalePending = null
                cancelledExpiry = null
            } else {
                lastVehicle = vehicle
                val queued = pendingAccepted
                pendingAccepted = null
                cancelledExpiry = queued?.expiry
                val stillFresh = queued != null && (queued.expiresAtNanos - System.nanoTime()) > 0L
                if (stillFresh && queued.socket.remoteDevice.address.equals(vehicle, ignoreCase = true) && queued.socket.isConnected) {
                    superseded = waiter
                    waiter = null
                    immediate = queued.socket
                    stalePending = null
                } else {
                    superseded = waiter
                    waiter = PendingWaiter(vehicle, future)
                    immediate = null
                    stalePending = queued?.socket
                }
            }
        }
        cancelledExpiry?.cancel(false)
        stalePending?.let(::closeQuietly)
        if (alreadyClosed) {
            future.completeExceptionally(BridgeClosedException())
            return
        }
        superseded?.socket?.completeExceptionally(BridgeClosedException())
        if (immediate != null && !future.complete(immediate)) {
            closeQuietly(immediate)
        }
    }

    fun cancelWaiter(future: CompletableFuture<BluetoothSocket>) {
        synchronized(this) {
            if (waiter?.socket === future) waiter = null
        }
        future.completeExceptionally(BridgeClosedException())
    }

    private fun acceptLoop() {
        try {
            while (!closed) {
                val socket = server.accept()
                deliver(socket)
            }
        } catch (failure: IOException) {
            if (!closed) warn("RFCOMM accept loop ended", failure)
            closed = true
            failWaiter(failure)
        } finally {
            closed = true
            PersistentRfcommServers.forget(service, this)
            closeServerQuietly()
            discardPendingAccepted()
            failWaiter(BridgeClosedException())
        }
    }

    private fun deliver(socket: BluetoothSocket) {
        val target: PendingWaiter?
        val replaced: QueuedSocket?
        var queuedForExpiry: QueuedSocket? = null
        var discardIncoming = false
        synchronized(this) {
            val pending = waiter
            if (closed) {
                target = null
                replaced = null
                discardIncoming = true
            } else if (pending != null && socket.remoteDevice.address.equals(pending.vehicle, ignoreCase = true)) {
                waiter = null
                target = pending
                replaced = null
            } else if (pending == null && (lastVehicle == null || socket.remoteDevice.address.equals(lastVehicle, ignoreCase = true))) {
                target = null
                replaced = pendingAccepted
                val queued = QueuedSocket(
                    socket = socket,
                    expiresAtNanos = System.nanoTime() + PersistentRfcommServers.pendingAcceptedTtlNanos,
                )
                pendingAccepted = queued
                queuedForExpiry = queued
            } else {
                target = null
                replaced = null
                discardIncoming = true
            }
        }
        if (replaced != null) {
            replaced.expiry?.cancel(false)
            closeQuietly(replaced.socket)
        }
        if (discardIncoming) {
            closeQuietly(socket)
            return
        }
        val queued = queuedForExpiry
        if (queued != null) {
            val expiry = PersistentRfcommServers.schedulePendingExpiry { expirePending(queued) }
            val stillQueued = synchronized(this) {
                if (pendingAccepted === queued && !closed) {
                    queued.expiry = expiry
                    true
                } else {
                    false
                }
            }
            if (!stillQueued) {
                expiry.cancel(false)
            }
            return
        }
        if (target != null && !target.socket.complete(socket)) {
            closeQuietly(socket)
        }
    }

    private fun expirePending(expected: QueuedSocket) {
        val expired = synchronized(this) {
            if (pendingAccepted === expected) {
                pendingAccepted = null
                expected.socket
            } else {
                null
            }
        }
        expired?.let(::closeQuietly)
    }

    private fun failWaiter(failure: Throwable) {
        val pending = synchronized(this) {
            val current = waiter
            waiter = null
            current
        }
        pending?.socket?.completeExceptionally(failure)
    }

    private fun discardPendingAccepted() {
        val queued = synchronized(this) {
            val current = pendingAccepted
            pendingAccepted = null
            current
        }
        if (queued != null) {
            queued.expiry?.cancel(false)
            closeQuietly(queued.socket)
        }
    }

    private fun closeServerQuietly() = closeQuietly(server)

    private fun closeQuietly(closeable: Closeable) {
        try {
            closeable.close()
        } catch (_: IOException) {
        }
    }

    override fun close() {
        closed = true
        closeServerQuietly()
        discardPendingAccepted()
        failWaiter(BridgeClosedException())
    }
}

internal sealed interface RfcommOpening : Closeable {
    fun open(): BluetoothSocket
}

internal class RfcommDial(private val socket: BluetoothSocket) : RfcommOpening {
    override fun open(): BluetoothSocket = socket.apply { connect() }

    override fun close() = socket.close()
}

internal class RfcommListen(
    private val server: PersistentRfcommServer,
    private val vehicle: String,
) : RfcommOpening {
    private val accepted = CompletableFuture<BluetoothSocket>()

    override fun open(): BluetoothSocket {
        server.awaitVehicle(vehicle, accepted)
        return try {
            accepted.get()
        } catch (failure: ExecutionException) {
            when (val cause = failure.cause) {
                is IOException -> throw cause
                is Throwable -> throw IOException("RFCOMM accept failed", cause)
                else -> throw IOException("RFCOMM accept failed", failure)
            }
        } catch (interrupted: InterruptedException) {
            Thread.currentThread().interrupt()
            throw IOException("RFCOMM accept interrupted", interrupted)
        }
    }

    override fun close() = server.cancelWaiter(accepted)
}

private enum class BridgeDirection(val label: String) {
    INBOUND("inbound"),
    OUTBOUND("outbound"),
}

internal class BluetoothBridge(
    private val opening: RfcommOpening,
    private val bridge: ParcelFileDescriptor,
    private val inboundBufferSize: Int,
    private val outboundBufferSize: Int,
) : Closeable {
    private val closed = CompletableFuture<Unit>()
    private val closing = AtomicBoolean(false)
    private val connected = CompletableFuture<BluetoothSocket>()

    @Volatile
    private var workers: List<Thread> = emptyList()

    fun connect() {
        val socket = opening.open()
        connected.complete(socket)
        if (closed.isDone) {
            socket.close()
            throw BridgeClosedException()
        }
        val started = listOf(
            Thread {
                copy(
                    input = socket.inputStream,
                    output = FileOutputStream(bridge.fileDescriptor),
                    bufferSize = inboundBufferSize,
                    direction = BridgeDirection.INBOUND,
                )
            },
            Thread {
                copy(
                    input = FileInputStream(bridge.fileDescriptor),
                    output = socket.outputStream,
                    bufferSize = outboundBufferSize,
                    direction = BridgeDirection.OUTBOUND,
                )
            },
        )
        workers = started
        try {
            started.forEach(Thread::start)
        } catch (failure: Throwable) {
            close()
            throw failure
        }
    }

    private fun copy(
        input: InputStream,
        output: OutputStream,
        bufferSize: Int,
        direction: BridgeDirection,
    ) {
        try {
            val buffer = ByteArray(bufferSize)
            while (true) {
                val count = input.read(buffer)
                if (count < 0) break
                output.write(buffer, 0, count)
                output.flush()
            }
        } catch (failure: IOException) {
            if (!closing.get()) warn("Bluetooth bridge ${direction.label} copy failed", failure)
        } finally {
            release()
        }
    }

    private fun release() {
        if (!closed.complete(Unit)) return
        listOfNotNull(opening, connected.getNow(null), bridge).forEach { endpoint ->
            try {
                endpoint.close()
            } catch (_: IOException) {
            }
        }
    }

    override fun close() {
        closing.set(true)
        release()
        var interrupted: InterruptedException? = null
        workers.forEach { worker ->
            if (worker !== Thread.currentThread()) {
                try {
                    worker.join()
                } catch (failure: InterruptedException) {
                    interrupted?.addSuppressed(failure) ?: run { interrupted = failure }
                }
            }
        }
        interrupted?.let { throw it }
    }
}

internal data class VpnRouteFact(val prefixLength: Int, val type: Int)

private const val BLOCKED_REASON_LOCKDOWN_VPN = 16

internal class VehicleNetworkFacts(
    private val blockedReasons: Int,
    val canBypassVpn: Boolean,
    val vpnApplies: Boolean,
    val vpnRoutes: Array<VpnRouteFact>,
    val interfaceName: String?,
) {
    val blockedByLockdownVpn: Boolean
        get() = (blockedReasons and BLOCKED_REASON_LOCKDOWN_VPN) != 0

    val blockedByOtherReason: Boolean
        get() = (blockedReasons and BLOCKED_REASON_LOCKDOWN_VPN.inv()) != 0
}

internal object VehicleWifiRequests {
    private val shared = HashMap<NetworkRequest, SharedWifiRequest>()
    private val leases = HashMap<SharedWifiRequest, Int>()

    @Synchronized
    fun lease(context: Context, request: NetworkRequest): WifiLease {
        val appContext = context.applicationContext ?: context
        val filed = shared.getOrPut(request) {
            SharedWifiRequest(
                appContext,
                appContext.getSystemService(ConnectivityManager::class.java),
                request,
            )
        }
        leases[filed] = (leases[filed] ?: 0) + 1
        return WifiLease(filed)
    }

    @Synchronized
    fun retain(filed: SharedWifiRequest): WifiLease? {
        if (shared[filed.request] !== filed) return null
        leases[filed] = (leases[filed] ?: 0) + 1
        return WifiLease(filed)
    }

    @Synchronized
    fun release(filed: SharedWifiRequest) {
        val remaining = (leases[filed] ?: 0) - 1
        if (remaining > 0) {
            leases[filed] = remaining
            return
        }
        leases.remove(filed)
        forget(filed)
        filed.unregister()
    }

    @Synchronized
    fun forget(filed: SharedWifiRequest) {
        if (shared[filed.request] === filed) shared.remove(filed.request)
    }
}

internal class SharedWifiRequest(
    private val context: Context,
    private val connectivity: ConnectivityManager,
    val request: NetworkRequest,
) {
    val selection = CompletableFuture<Network>()

    @Volatile
    private var blockedReasons = 0

    private val callback = object : ConnectivityManager.NetworkCallback() {
        fun onBlockedStatusChanged(network: Network, blockedReasons: Int) {
            this@SharedWifiRequest.blockedReasons = blockedReasons
            selection.complete(network)
        }

        override fun onUnavailable() {
            VehicleWifiRequests.forget(this@SharedWifiRequest)
            selection.completeExceptionally(WifiUnavailableException())
        }

        override fun onLost(network: Network) {
            VehicleWifiRequests.forget(this@SharedWifiRequest)
            selection.completeExceptionally(WifiLostException())
        }
    }

    init {
        connectivity.requestNetwork(request, callback)
    }

    fun facts(endpointHost: String): VehicleNetworkFacts {
        val network = selection.get()
        val canBypassVpn = context.checkSelfPermission(
            Manifest.permission.CONNECTIVITY_USE_RESTRICTED_NETWORKS,
        ) == PackageManager.PERMISSION_GRANTED
        val vpn = connectivity.activeNetwork?.takeIf { active ->
            connectivity.getNetworkCapabilities(active)?.hasTransport(NetworkCapabilities.TRANSPORT_VPN) == true
        }
        val endpoint = InetAddress.getByName(endpointHost)
        val vpnRoutes = vpn?.let { connectivity.getLinkProperties(it)?.routes }.orEmpty()
            .filter { it.matches(endpoint) }
            .map { VpnRouteFact(prefixLength = it.destination.prefixLength, type = it.type) }
        return VehicleNetworkFacts(
            blockedReasons = blockedReasons,
            canBypassVpn = canBypassVpn,
            vpnApplies = vpn != null,
            vpnRoutes = vpnRoutes.toTypedArray(),
            interfaceName = connectivity.getLinkProperties(network)?.interfaceName,
        )
    }

    fun unregister() {
        selection.completeExceptionally(WifiRequestClosedException())
        connectivity.unregisterNetworkCallback(callback)
    }
}

internal class WifiLease(private val filed: SharedWifiRequest) : Closeable {
    private val closed = CompletableFuture<Unit>()

    fun networkHandle(): Long {
        CompletableFuture.anyOf(filed.selection, closed).exceptionally { null }.get()
        if (closed.isDone) throw WifiRequestClosedException()
        return filed.selection.get().networkHandle
    }

    fun vehicleNetwork(endpointHost: String): VehicleNetworkFacts = filed.facts(endpointHost)

    fun retain(): WifiLease? = VehicleWifiRequests.retain(filed)

    override fun close() {
        if (closed.complete(Unit)) VehicleWifiRequests.release(filed)
    }
}

private class BluetoothMissingException : IOException()

private class BridgeClosedException : IOException()

private class WifiUnavailableException : IOException()

private class WifiLostException : IOException()

private class WifiRequestClosedException : IOException()
