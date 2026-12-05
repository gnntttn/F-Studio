// SPDX-License-Identifier: AGPL-3.0-or-later

package app.concat.editor.update

import android.content.Context
import android.content.Intent
import android.net.Uri
import android.os.Build
import android.provider.Settings
import androidx.core.content.FileProvider
import app.concat.editor.BuildConfig
import java.io.File
import java.net.HttpURLConnection
import java.net.URL
import java.security.MessageDigest
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.withContext
import org.json.JSONArray
import org.json.JSONObject

internal data class AvailableUpdate(
    val version: String,
    val versionCode: Long,
    val url: String,
    val bytes: Long,
    val sha256: String,
)

internal object AppUpdates {
    private val repo = BuildConfig.UPDATE_REPOSITORY
    val enabled: Boolean get() = repo.isNotBlank() && !repo.equals("jub0t/Concat", ignoreCase = true)
    private val versionPattern = Regex("v(0|[1-9][0-9]*)\\.(0|[1-9][0-9]*)\\.(0|[1-9][0-9]*)")
    private val shaPattern = Regex("[a-fA-F0-9]{64}")
    private val assetHosts = setOf("github.com", "release-assets.githubusercontent.com", "objects.githubusercontent.com")
    private const val maxApkSize = 512L * 1024 * 1024

    suspend fun check(): AvailableUpdate? = withContext(Dispatchers.IO) {
        if (!enabled) return@withContext null
        if ("arm64-v8a" !in Build.SUPPORTED_ABIS) return@withContext null
        val releases = JSONArray(getBody("https://api.github.com/repos/$repo/releases?per_page=20", setOf("api.github.com")))
        val candidate = (0 until releases.length()).mapNotNull { index ->
            val release = releases.optJSONObject(index) ?: return@mapNotNull null
            if (release.optBoolean("draft") || release.optBoolean("prerelease")) return@mapNotNull null
            val tag = release.optString("tag_name")
            val version = versionPattern.matchEntire(tag) ?: return@mapNotNull null
            val parts = version.groupValues.drop(1).map { it.toIntOrNull() ?: return@mapNotNull null }
            if (parts.any { it !in 0..255 }) return@mapNotNull null
            val code = ((1 shl 24) + (parts[0] shl 16) + (parts[1] shl 8) + parts[2]).toLong()
            val assets = release.optJSONArray("assets") ?: return@mapNotNull null
            val name = "F-Studio-${tag.removePrefix("v")}-android-arm64.apk"
            if (code <= BuildConfig.VERSION_CODE || (0 until assets.length()).none {
                assets.optJSONObject(it)?.optString("name") == name
            }) return@mapNotNull null
            Triple(tag, code, name)
        }.maxByOrNull { it.second } ?: return@withContext null
        val (tag, code, name) = candidate
        val base = "https://github.com/$repo/releases/download/$tag/"
        val manifest = JSONObject(getBody(base + "manifest.json", assetHosts))
        check(manifest.optString("tag") == tag) { "Release manifest tag mismatch" }
        val apk = manifest.optJSONObject("binaries")?.optJSONObject("android")?.optJSONObject("arm64")
            ?.optJSONObject("apk") ?: return@withContext null
        val file = apk.getString("file")
        val bytes = apk.getLong("bytes")
        val digest = apk.getString("sha256")
        check(file == name && bytes in 1..maxApkSize && digest.matches(shaPattern)) {
            "Invalid Android update metadata"
        }
        check(apk.getString("url") == base + file) { "Unexpected APK location" }
        AvailableUpdate(tag.removePrefix("v"), code, base + file, bytes, digest)
    }

    suspend fun download(context: Context, update: AvailableUpdate): File = withContext(Dispatchers.IO) {
        val folder = File(context.cacheDir, "updates").apply { mkdirs() }
        val finalFile = File(folder, "F-Studio-${update.version}.apk")
        val partial = File.createTempFile("update-", ".apk", folder)
        val hash = MessageDigest.getInstance("SHA-256")
        try {
            val connection = connect(update.url, assetHosts)
            try {
                check(connection.responseCode == 200) { "Download returned HTTP ${connection.responseCode}" }
                connection.inputStream.use { input ->
                    partial.outputStream().use { output ->
                        val buffer = ByteArray(64 * 1024)
                        var size = 0L
                        while (true) {
                            ensureActive()
                            val read = input.read(buffer)
                            if (read < 0) break
                            size += read
                            check(size <= update.bytes) { "APK is larger than expected" }
                            hash.update(buffer, 0, read)
                            output.write(buffer, 0, read)
                        }
                        check(size == update.bytes) { "Incomplete APK" }
                    }
                }
            } finally { connection.disconnect() }
            val digest = hash.digest().joinToString("") { "%02x".format(it.toInt() and 0xff) }
            check(digest.equals(update.sha256, ignoreCase = true)) { "APK checksum mismatch" }
            @Suppress("DEPRECATION")
            val archive = context.packageManager.getPackageArchiveInfo(partial.path, 0)
                ?: error("Invalid APK")
            @Suppress("DEPRECATION")
            val archiveCode = if (Build.VERSION.SDK_INT >= 28) archive.longVersionCode else archive.versionCode.toLong()
            check(archive.packageName == context.packageName && archiveCode == update.versionCode) {
                "APK does not match this app and version"
            }
            check(partial.renameTo(finalFile)) { "Could not save the verified APK" }
            finalFile
        } finally { partial.delete() }
    }

    fun canInstall(context: Context): Boolean = context.packageManager.canRequestPackageInstalls()

    fun openPermission(context: Context) {
        context.startActivity(Intent(Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES, Uri.parse("package:${context.packageName}")))
    }

    fun install(context: Context, apk: File) {
        val uri = FileProvider.getUriForFile(context, "${context.packageName}.files", apk)
        // Android verifies the installed app's signing certificate before replacing it.
        context.startActivity(Intent(Intent.ACTION_VIEW).apply {
            setDataAndType(uri, "application/vnd.android.package-archive")
            addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
        })
    }

    private fun getBody(url: String, hosts: Set<String>): String {
        val connection = connect(url, hosts)
        return try {
            check(connection.responseCode == 200) { "Update check returned HTTP ${connection.responseCode}" }
            connection.inputStream.bufferedReader(Charsets.UTF_8).use { reader ->
                val body = CharArray(1048576)
                var size = 0
                while (size < body.size) {
                    val read = reader.read(body, size, body.size - size)
                    if (read < 0) break
                    size += read
                }
                check(size < body.size) { "Update manifest is too large" }
                String(body, 0, size)
            }
        } finally { connection.disconnect() }
    }

    private fun connect(address: String, hosts: Set<String>): HttpURLConnection {
        var url = URL(address)
        repeat(5) {
            check(url.protocol == "https" && url.host in hosts && url.userInfo == null) { "Unexpected update host" }
            val connection = (url.openConnection() as HttpURLConnection).apply {
                connectTimeout = 12_000
                readTimeout = 20_000
                instanceFollowRedirects = false
                setRequestProperty("User-Agent", "F-Studio")
            }
            val code = try { connection.responseCode } catch (error: Exception) {
                connection.disconnect()
                throw error
            }
            if (code !in listOf(301, 302, 303, 307, 308)) return connection
            val location = connection.getHeaderField("Location")
            connection.disconnect()
            url = URL(url, location ?: error("Update redirect has no destination"))
        }
        error("Too many update redirects")
    }
}
