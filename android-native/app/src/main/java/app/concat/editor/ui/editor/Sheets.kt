// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Jareer Abdullah

package app.concat.editor.ui.editor

import android.Manifest
import android.content.pm.PackageManager
import android.os.Build
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.FilterChip
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextDirection
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.core.content.ContextCompat
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import app.concat.editor.R
import app.concat.editor.export.EXPORT_RATES
import app.concat.editor.export.EXPORT_SIDES
import app.concat.editor.export.ExportQuality
import app.concat.editor.export.ExportState
import app.concat.editor.export.outputSize
import app.concat.editor.export.resolutionLabel
import app.concat.editor.models.sizeLabel
import app.concat.editor.ui.Palette

/** Settings, then progress and Cancel, then Share: the export from start to end. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun ExportSheet(model: EditorViewModel, onDismiss: () -> Unit) {
    val context = LocalContext.current
    val state by model.exports.state.collectAsStateWithLifecycle()
    val editor by model.ui.collectAsStateWithLifecycle()
    val selection = model.exports.choice
    val choice by selection.collectAsStateWithLifecycle()
    // The progress notification needs the permission from API 33; the
    // export runs either way. Read the current choice even if the request
    // starts in the same click that picked a different retry format.
    val askNotifications = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) {
        model.export(selection.value)
    }
    fun start() {
        val needs = Build.VERSION.SDK_INT >= 33 &&
            ContextCompat.checkSelfPermission(context, Manifest.permission.POST_NOTIFICATIONS) != PackageManager.PERMISSION_GRANTED
        if (needs) askNotifications.launch(Manifest.permission.POST_NOTIFICATIONS) else model.export(selection.value)
    }
    val close = {
        model.exports.dismiss()
        onDismiss()
    }

    ModalBottomSheet(
        onDismissRequest = { if (state !is ExportState.Running) close() else onDismiss() },
        sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true),
    ) {
        // Keep all export controls reachable on a phone in landscape.
        Column(
            Modifier.fillMaxWidth().verticalScroll(rememberScrollState()).padding(16.dp),
            verticalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            when (val now = state) {
                ExportState.Idle -> {
                    Text(stringResource(R.string.common_export), fontWeight = FontWeight.SemiBold, fontSize = 16.sp)
                    val view = editor.view
                    Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                        ExportLabel(stringResource(R.string.export_resolution), Modifier.weight(1f))
                        if (view != null) {
                            val (width, height) = outputSize(view.width, view.height, choice.shortSide)
                            Text(
                                "$width × $height", fontWeight = FontWeight.SemiBold,
                                style = TextStyle(textDirection = TextDirection.Ltr),
                            )
                        }
                    }
                    ExportChips(
                        EXPORT_SIDES, choice.shortSide,
                        { side -> resolutionLabel(view?.width ?: 0, view?.height ?: 0, side) },
                    ) {
                        model.exports.select(selection.value.copy(shortSide = it))
                    }
                    ExportLabel(stringResource(R.string.common_frameRate))
                    val asTimeline = stringResource(R.string.export_asTheTimeline)
                    ExportChips(listOf<Int?>(null) + EXPORT_RATES, choice.fps, { it?.toString() ?: asTimeline }) {
                        model.exports.select(selection.value.copy(fps = it))
                    }
                    ExportLabel(stringResource(R.string.phoneExport_quality))
                    ExportChips(ExportQuality.entries, choice.quality, { stringResource(it.label) }) {
                        model.exports.select(selection.value.copy(quality = it))
                    }
                    if (view != null && view.duration > 0) {
                        val bytes = choice.estimate(view.width, view.height, view.fps, view.duration)
                        Text(stringResource(R.string.phoneExport_estimate, sizeLabel(bytes)), color = Palette.muted, fontSize = 12.sp)
                    }
                    Button(onClick = ::start, modifier = Modifier.fillMaxWidth()) { Text(stringResource(R.string.common_export)) }
                }
                is ExportState.Running -> {
                    Text(stringResource(R.string.phoneSheets_exporting, now.title), fontWeight = FontWeight.SemiBold, fontSize = 16.sp)
                    LinearProgressIndicator(progress = { now.fraction }, modifier = Modifier.fillMaxWidth())
                    Text(stringResource(R.string.phoneSheets_progress, (now.fraction * 100).toInt(), now.stage), color = Palette.muted, fontSize = 12.sp)
                    Text(stringResource(R.string.phoneSheets_carriesOn), color = Palette.muted, fontSize = 12.sp)
                    OutlinedButton(onClick = model.exports::cancel, modifier = Modifier.fillMaxWidth()) { Text(stringResource(R.string.common_cancel)) }
                }
                is ExportState.Done -> {
                    Text(stringResource(R.string.phoneSheets_exported), fontWeight = FontWeight.SemiBold, fontSize = 16.sp)
                    Text(now.note ?: stringResource(R.string.phoneExport_savedToMovies), color = Palette.muted, fontSize = 12.sp)
                    Button(
                        onClick = { context.startActivity(model.exports.shareIntent(now)) },
                        modifier = Modifier.fillMaxWidth(),
                    ) { Text(stringResource(R.string.phoneSheets_share)) }
                    OutlinedButton(onClick = close, modifier = Modifier.fillMaxWidth()) { Text(stringResource(R.string.phoneCommon_done)) }
                }
                is ExportState.Failed -> {
                    Text(stringResource(if (now.cancelled) R.string.phoneSheets_cancelled else R.string.phoneSheets_failed), fontWeight = FontWeight.SemiBold, fontSize = 16.sp)
                    if (!now.cancelled) Text(now.message, color = Palette.muted, fontSize = 12.sp)
                    now.retry?.let { retry ->
                        val view = editor.view
                        val label = resolutionLabel(view?.width ?: 0, view?.height ?: 0, retry.shortSide)
                        Button(onClick = {
                            model.exports.select(retry)
                            start()
                        }, modifier = Modifier.fillMaxWidth()) {
                            Text(stringResource(R.string.voiceover_tryAgain) + " · $label / ${retry.fps} fps")
                        }
                    }
                    Button(onClick = { model.exports.dismiss() }, modifier = Modifier.fillMaxWidth()) { Text(stringResource(R.string.phoneCommon_back)) }
                }
            }
            Spacer(Modifier.height(8.dp).navigationBarsPadding())
        }
    }
}

@Composable
private fun ExportLabel(text: String, modifier: Modifier = Modifier) =
    Text(text, modifier = modifier, color = Palette.muted, fontSize = 12.sp, fontWeight = FontWeight.SemiBold)

/** Wrap on narrow phones so 4K is visible without a sideways swipe. */
@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun <T> ExportChips(options: List<T>, chosen: T, label: @Composable (T) -> String, onChoose: (T) -> Unit) {
    FlowRow(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        for (option in options) {
            FilterChip(selected = option == chosen, onClick = { onChoose(option) }, label = { Text(label(option)) })
        }
    }
}
