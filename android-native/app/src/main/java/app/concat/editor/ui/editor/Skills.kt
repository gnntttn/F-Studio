// SPDX-License-Identifier: AGPL-3.0-or-later

package app.concat.editor.ui.editor

import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.material3.Button
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import app.concat.editor.R
import app.concat.editor.engine.SkillInfo
import app.concat.editor.ui.components.ToolPanel
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.launch

@Composable
internal fun SkillsPanel(model: EditorViewModel, onClose: () -> Unit) {
    var skills by remember { mutableStateOf(emptyList<SkillInfo>()) }
    var selected by remember { mutableStateOf<String?>(null) }
    var importing by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf<String?>(null) }
    val fallback = stringResource(R.string.phoneEditor_didNotWork, "Skills")
    val scope = rememberCoroutineScope()
    LaunchedEffect(model) {
        try {
            skills = model.listSkills()
        } catch (failure: CancellationException) {
            throw failure
        } catch (failure: Exception) {
            error = failure.message ?: fallback
        }
    }
    val picker = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { uri ->
        if (uri != null && !importing) scope.launch {
            importing = true
            error = null
            try {
                val previous = skills.map { it.id }.toSet()
                skills = model.installSkill(uri)
                selected = skills.firstOrNull { it.id !in previous }?.id ?: selected
            } catch (failure: CancellationException) {
                throw failure
            } catch (failure: Exception) {
                error = failure.message ?: fallback
            } finally {
                importing = false
            }
        }
    }

    ToolPanel(title = "Skills", onClose = onClose) {
        OutlinedButton(
            modifier = Modifier.fillMaxWidth(),
            enabled = !importing,
            onClick = { picker.launch(arrayOf("application/zip", "application/x-zip-compressed", "application/octet-stream")) },
        ) { Text(stringResource(R.string.lib_importMedia) + " · ZIP") }
        error?.let { Text(it) }
        for (skill in skills) {
            OutlinedButton(modifier = Modifier.fillMaxWidth(), onClick = { selected = skill.id }) {
                Text(when (skill.id) {
                    "builtin-push-in" -> stringResource(R.string.cinema_pushIn)
                    "builtin-speed-dip" -> stringResource(R.string.cinema_speedDip)
                    else -> skill.name
                })
            }
            if (selected == skill.id) {
                Text(skill.summary)
                Button(
                    modifier = Modifier.fillMaxWidth(),
                    onClick = {
                        model.applySkill(skill.id)
                        onClose()
                    },
                ) { Text(stringResource(R.string.common_apply)) }
            }
        }
    }
}
