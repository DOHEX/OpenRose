package org.openrose.spike

import android.Manifest
import android.app.Activity
import android.content.Intent
import android.content.pm.PackageManager
import android.os.Build
import android.os.Bundle
import android.util.Log
import com.longbridge.nsh.NshView

/** Hosts the TSX bundle in assets/nsh and answers its `host.call`s. */
class MainActivity : Activity() {
    private lateinit var nsh: NshView

    override fun onCreate(state: Bundle?) {
        super.onCreate(state)
        nsh = NshView(this)
        nsh.setErrorListener { message -> Log.e(TAG, message) }
        nsh.handle("ping") { data, reply ->
            Log.i(TAG, "ping from tsx: $data")
            reply.resolve(mapOf("pong" to true, "sdk" to Build.VERSION.SDK_INT))
        }
        nsh.handle("service.start") { _, reply ->
            if (missingPermissions().isNotEmpty()) {
                requestPermissions(missingPermissions().toTypedArray(), REQUEST_PERMISSIONS)
                reply.reject("permissions requested; call again after granting")
            } else {
                startForegroundService(Intent(this, RoseForegroundService::class.java))
                reply.resolve(true)
            }
        }
        nsh.handle("service.stop") { _, reply ->
            stopService(Intent(this, RoseForegroundService::class.java))
            reply.resolve(true)
        }
        setContentView(nsh)
        nsh.loadAssetBundle("nsh")
    }

    private fun missingPermissions(): List<String> =
        listOf(Manifest.permission.BLUETOOTH_CONNECT, Manifest.permission.POST_NOTIFICATIONS)
            .filter { checkSelfPermission(it) != PackageManager.PERMISSION_GRANTED }

    @Suppress("OVERRIDE_DEPRECATION", "DEPRECATION")
    override fun onBackPressed() {
        if (!nsh.handleBack()) super.onBackPressed()
    }

    override fun onDestroy() {
        nsh.destroy()
        super.onDestroy()
    }

    private companion object {
        const val TAG = "OpenRoseSpike"
        const val REQUEST_PERMISSIONS = 1
    }
}
