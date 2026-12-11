// SPDX-License-Identifier: AGPL-3.0-or-later

package app.concat.editor.ui.editor

import android.graphics.Bitmap
import android.graphics.BitmapFactory
import androidx.compose.foundation.Image
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.FilterChip
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.unit.dp
import app.concat.editor.R
import app.concat.editor.engine.ImageGenerationException
import app.concat.editor.ui.components.AccentButton
import app.concat.editor.ui.components.ToolPanel
import app.concat.editor.ui.icons.ConcatIcons
import app.concat.editor.ui.theme.Spacing
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

private val imageRatios = listOf("1:1", "9:16", "16:9")
private data class GeneratedImage(val bytes: ByteArray, val extension: String, val preview: Bitmap)

private fun previewOf(bytes: ByteArray): GeneratedImage {
    val size = BitmapFactory.Options().apply { inJustDecodeBounds = true }
    BitmapFactory.decodeByteArray(bytes, 0, bytes.size, size)
    val extension = when (size.outMimeType) {
        "image/png" -> "png"
        "image/jpeg" -> "jpg"
        "image/webp" -> "webp"
        else -> throw ImageGenerationException()
    }
    if (size.outWidth !in 1..4096 || size.outHeight !in 1..4096) throw ImageGenerationException()
    val scale = BitmapFactory.Options().apply {
        inSampleSize = 1
        while (maxOf(size.outWidth, size.outHeight) / inSampleSize > 768) inSampleSize *= 2
    }
    val bitmap = BitmapFactory.decodeByteArray(bytes, 0, bytes.size, scale) ?: throw ImageGenerationException()
    return GeneratedImage(bytes, extension, bitmap)
}

@Composable
internal fun AiImagePanel(model: EditorViewModel, onClose: () -> Unit) {
    val scope = rememberCoroutineScope()
    val focus = LocalFocusManager.current
    var key by remember { mutableStateOf("") }
    var modelId by remember { mutableStateOf("gemini-2.5-flash-image") }
    var prompt by remember { mutableStateOf("") }
    var ratio by remember { mutableStateOf(imageRatios.first()) }
    var working by remember { mutableStateOf(false) }
    var result by remember { mutableStateOf<GeneratedImage?>(null) }
    var failure by remember { mutableStateOf<ImageGenerationException?>(null) }
    val title = stringResource(R.string.aiImage_title)

    ToolPanel(title, onClose = onClose, modifier = Modifier.imePadding()) {
        Text("Google AI Studio / Gemini")
        OutlinedTextField(
            value = key,
            onValueChange = { key = it.take(512) },
            label = { Text(stringResource(R.string.ai_key)) },
            visualTransformation = PasswordVisualTransformation(),
            keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Password),
            singleLine = true,
            modifier = Modifier.fillMaxWidth(),
        )
        OutlinedTextField(
            value = modelId,
            onValueChange = { modelId = it.take(128) },
            label = { Text(stringResource(R.string.ai_model)) },
            singleLine = true,
            modifier = Modifier.fillMaxWidth(),
        )
        OutlinedTextField(
            value = prompt,
            onValueChange = { prompt = it.take(4000) },
            label = { Text(stringResource(R.string.aiImage_prompt)) },
            minLines = 2,
            maxLines = 4,
            modifier = Modifier.fillMaxWidth(),
        )
        Row(horizontalArrangement = Arrangement.spacedBy(Spacing.sm)) {
            imageRatios.forEach { option ->
                FilterChip(selected = ratio == option, onClick = { ratio = option }, label = { Text(option) })
            }
        }
        AccentButton(
            text = if (working) stringResource(R.string.phoneCommon_loading) else title,
            enabled = !working && key.isNotBlank() && modelId.isNotBlank() && prompt.isNotBlank(),
            icon = ConcatIcons.Sparkle,
            onClick = {
                if (!working) {
                    focus.clearFocus()
                    working = true
                    failure = null
                    result = null
                    val requestKey = key
                    val requestModel = modelId
                    val requestPrompt = prompt
                    val requestRatio = ratio
                    scope.launch {
                        try {
                            val bytes = model.generateImage(requestKey, requestModel, requestPrompt, requestRatio)
                            result = withContext(Dispatchers.Default) { previewOf(bytes) }
                        } catch (error: CancellationException) {
                            throw error
                        } catch (error: ImageGenerationException) {
                            failure = error
                        } catch (_: Exception) {
                            failure = ImageGenerationException()
                        } finally {
                            working = false
                        }
                    }
                }
            },
        )
        failure?.let { error ->
            Text(when {
                error.status != null -> stringResource(R.string.ai_providerError, error.status)
                error.network -> stringResource(R.string.ai_network)
                else -> stringResource(R.string.aiImage_failed)
            })
        }
        result?.let { generated ->
            Image(
                bitmap = remember(generated.preview) { generated.preview.asImageBitmap() },
                contentDescription = stringResource(R.string.aiImage_image),
                contentScale = ContentScale.Fit,
                modifier = Modifier.fillMaxWidth().heightIn(max = 220.dp),
            )
            AccentButton(
                text = "+ " + stringResource(R.string.phoneTimeline_addMedia),
                onClick = {
                    model.placeGeneratedImage(generated.bytes, generated.extension)
                    onClose()
                },
            )
        }
    }
}
