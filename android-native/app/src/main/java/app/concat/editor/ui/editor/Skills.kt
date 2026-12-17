// SPDX-License-Identifier: AGPL-3.0-or-later

package app.concat.editor.ui.editor

import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.material3.OutlinedTextField
import androidx.compose.ui.text.input.PasswordVisualTransformation
import app.concat.editor.engine.DirectorPlan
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

    var director by remember { mutableStateOf(false) }
    if (director) {
        DirectorPanel(model, onClose)
        return
    }
    ToolPanel(title = "Skills", onClose = onClose) {
        Button(modifier = Modifier.fillMaxWidth(), onClick = { director = true }) { Text("AI Director · Motion Graphics") }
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

@Composable
private fun DirectorPanel(editor: EditorViewModel, close: () -> Unit) {
    val scope = rememberCoroutineScope()
    var provider by remember { mutableStateOf(0) }
    var key by remember { mutableStateOf("") }
    var model by remember { mutableStateOf("openrouter/free") }
    var prompt by remember { mutableStateOf("") }
    var busy by remember { mutableStateOf(false) }
    var plan by remember { mutableStateOf<DirectorPlan?>(null) }
    val providers = listOf("OpenRouter", "OpenAI", "Google Gemini", "Claude")
    ToolPanel(title = "AI Director · Motion Graphics", onClose = close) {
        Text(stringResource(R.string.director_notice))
        for ((index, name) in providers.withIndex()) {
            OutlinedButton(enabled = !busy, onClick = {
                if (provider != index) {
                    provider = index
                    key = ""
                    model = if (index == 0) "openrouter/free" else ""
                    plan = null
                }
            }) { Text(if (provider == index) "✓ $name" else name) }
        }
        OutlinedTextField(model, { model = it.take(200); plan = null }, enabled = !busy,
            label = { Text(stringResource(R.string.ai_model)) }, singleLine = true)
        OutlinedTextField(key, { key = it.take(512); plan = null }, enabled = !busy,
            label = { Text(stringResource(R.string.ai_key)) }, singleLine = true,
            visualTransformation = PasswordVisualTransformation(),
            keyboardOptions = androidx.compose.foundation.text.KeyboardOptions(keyboardType = androidx.compose.ui.text.input.KeyboardType.Password))
        OutlinedTextField(prompt, { prompt = it.take(2000); plan = null }, enabled = !busy,
            label = { Text(stringResource(R.string.director_prompt)) }, maxLines = 4)
        Button(enabled = !busy && key.isNotBlank() && model.isNotBlank() && prompt.isNotBlank(), onClick = {
            busy = true
            plan = null
            scope.launch {
                try {
                    plan = editor.directorPreview(provider, model, key, prompt)
                } catch (cancel: CancellationException) {
                    throw cancel
                } catch (_: Exception) {
                    plan = DirectorPlan(-2, "") { false }
                } finally {
                    busy = false
                }
            }
        }) { Text(stringResource(if (busy) R.string.ai_working else R.string.common_preview)) }
        plan?.let { result ->
            Text(when (result.status) {
                0 -> result.summary
                -1 -> stringResource(R.string.ai_invalid)
                -2 -> stringResource(R.string.ai_network)
                -3 -> stringResource(R.string.ai_invalidPlan)
                else -> stringResource(R.string.ai_providerError, result.status)
            })
            if (result.status == 0) {
                Button(onClick = { editor.applyDirector(result); close() }) { Text(stringResource(R.string.ai_apply)) }
            }
        }
    }
}
