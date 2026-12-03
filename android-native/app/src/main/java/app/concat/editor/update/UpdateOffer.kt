// SPDX-License-Identifier: AGPL-3.0-or-later

package app.concat.editor.update

import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import app.concat.editor.R
import java.io.File
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.launch

@Composable
internal fun UpdateOffer(checkRequest: Int) {
    if (!AppUpdates.enabled) return
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    var update by remember { mutableStateOf<AvailableUpdate?>(null) }
    var downloaded by remember { mutableStateOf<File?>(null) }
    var downloading by remember { mutableStateOf(false) }
    var status by remember { mutableStateOf<Int?>(null) }
    LaunchedEffect(checkRequest) {
        try {
            val result = AppUpdates.check()
            if (result != update) downloaded = null
            update = result
            status = if (result == null && checkRequest > 0) R.string.fstudio_updates_current else null
        } catch (error: CancellationException) {
            throw error
        } catch (_: Exception) {
            if (checkRequest > 0) status = R.string.fstudio_updates_check_failed
        }
    }
    val release = update
    val message = status
    if (release == null && message == null) return
    AlertDialog(
        onDismissRequest = {
            if (!downloading) { update = null; status = null }
        },
        title = { Text(stringResource(R.string.fstudio_updates_title)) },
        text = {
            Text(when {
                downloading -> stringResource(R.string.fstudio_updates_downloading)
                message != null -> stringResource(message)
                release != null -> stringResource(R.string.fstudio_updates_available, release.version)
                else -> ""
            })
        },
        dismissButton = {
            if (release != null) TextButton(
                enabled = !downloading,
                onClick = { update = null; status = null },
            ) { Text(stringResource(R.string.fstudio_updates_later)) }
        },
        confirmButton = {
            TextButton(
                enabled = !downloading,
                onClick = {
                    if (release == null) {
                        status = null
                    } else {
                        scope.launch {
                            downloading = true
                            status = null
                            try {
                                val apk = downloaded ?: AppUpdates.download(context, release).also { downloaded = it }
                                if (AppUpdates.canInstall(context)) {
                                    AppUpdates.install(context, apk)
                                } else {
                                    status = R.string.fstudio_updates_permission
                                    AppUpdates.openPermission(context)
                                }
                            } catch (error: CancellationException) {
                                throw error
                            } catch (_: Exception) {
                                status = R.string.fstudio_updates_install_failed
                            } finally {
                                downloading = false
                            }
                        }
                    }
                },
            ) {
                Text(stringResource(if (release == null) R.string.fstudio_updates_close else R.string.fstudio_updates_install))
            }
        },
    )
}
