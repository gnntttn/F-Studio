// SPDX-License-Identifier: AGPL-3.0-or-later

package app.concat.editor.ui.editor

import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.util.AtomicFile
import androidx.compose.foundation.Image
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.size
import androidx.compose.material3.FilterChip
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.unit.dp
import app.concat.editor.R
import app.concat.editor.engine.GifLibraryException
import app.concat.editor.engine.GifPage
import app.concat.editor.engine.OnlineGif
import app.concat.editor.ui.components.AccentButton
import app.concat.editor.ui.components.GhostButton
import app.concat.editor.ui.components.ToolPanel
import app.concat.editor.ui.icons.ConcatIcons
import app.concat.editor.ui.theme.Spacing
import java.io.File
import java.io.IOException
import java.util.UUID
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.sync.Semaphore
import kotlinx.coroutines.sync.withPermit
import kotlinx.coroutines.withContext

private data class Search(val query: String = "", val stickers: Boolean = false, val page: Int = 1)
private val keyPattern = Regex("[a-zA-Z0-9_-]{1,256}")

private fun readKey(file: AtomicFile): String = try {
    file.readFully().decodeToString().takeIf(keyPattern::matches).orEmpty()
} catch (_: IOException) {
    ""
}

private fun saveKey(file: AtomicFile, key: String) {
    val stream = file.startWrite()
    try {
        stream.write(key.encodeToByteArray())
        file.finishWrite(stream)
    } catch (error: IOException) {
        file.failWrite(stream)
        throw error
    }
}

@Composable
internal fun GifLibraryPanel(model: EditorViewModel, onClose: () -> Unit) {
    val context = LocalContext.current
    val focus = LocalFocusManager.current
    val file = remember(context) { AtomicFile(File(context.noBackupFilesDir, "klipy-key")) }
    val customer = remember(context) {
        val prefs = context.getSharedPreferences("gif-library", 0)
        prefs.getString("customer", null) ?: UUID.randomUUID().toString().also {
            prefs.edit().putString("customer", it).apply()
        }
    }
    val locale = context.resources.configuration.locales[0].toLanguageTag()
    var saved by remember(file) { mutableStateOf(readKey(file)) }
    var draft by remember { mutableStateOf("") }
    var query by remember { mutableStateOf("") }
    var search by remember { mutableStateOf(Search()) }
    var retry by remember { mutableStateOf(0) }
    var result by remember { mutableStateOf<GifPage?>(null) }
    var busy by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf<Int?>(null) }
    val previews = remember { Semaphore(3) }

    fun connect(value: String) {
        try {
            saveKey(file, value)
            saved = value
            draft = ""
            error = null
            retry++
            focus.clearFocus()
        } catch (_: IOException) {
            error = R.string.gifLibrary_failed
        }
    }

    LaunchedEffect(saved, search, retry) {
        result = null
        if (saved.isEmpty()) return@LaunchedEffect
        busy = true
        error = null
        try {
            result = model.browseGifs(saved, customer, locale, search.query, search.stickers, search.page)
        } catch (cancelled: CancellationException) {
            throw cancelled
        } catch (failure: GifLibraryException) {
            error = when (failure.reason) {
                "key" -> R.string.gifLibrary_badKey
                "limit" -> R.string.gifLibrary_limit
                else -> R.string.gifLibrary_failed
            }
        } catch (_: Exception) {
            error = R.string.gifLibrary_failed
        } finally {
            busy = false
        }
    }

    ToolPanel(stringResource(R.string.gifLibrary_title), onClose = onClose, modifier = Modifier.imePadding()) {
        Text("Powered by KLIPY")
        if (saved.isEmpty() || error == R.string.gifLibrary_badKey) {
            Text(stringResource(R.string.gifLibrary_help))
            OutlinedTextField(
                value = draft,
                onValueChange = { draft = it.take(256) },
                label = { Text("KLIPY " + stringResource(R.string.ai_key)) },
                visualTransformation = PasswordVisualTransformation(),
                singleLine = true,
                modifier = Modifier.fillMaxWidth(),
            )
            AccentButton(
                text = stringResource(R.string.gifLibrary_connect),
                enabled = keyPattern.matches(draft.trim()),
                onClick = { connect(draft.trim()) },
            )
        }
        if (saved.isNotEmpty()) {
            GhostButton(stringResource(R.string.gifLibrary_removeKey), onClick = { connect("") })
            OutlinedTextField(
                value = query,
                onValueChange = { query = it.take(100) },
                label = { Text(stringResource(R.string.phoneCommon_search)) },
                singleLine = true,
                modifier = Modifier.fillMaxWidth(),
            )
            Row(horizontalArrangement = Arrangement.spacedBy(Spacing.sm)) {
                FilterChip(!search.stickers, onClick = { search = Search(query.trim()) }, label = { Text("GIF") })
                FilterChip(
                    search.stickers,
                    onClick = { search = Search(query.trim(), stickers = true) },
                    label = { Text(stringResource(R.string.mediaPane_stickers)) },
                )
            }
            AccentButton(
                text = stringResource(R.string.phoneCommon_search),
                enabled = !busy,
                onClick = {
                    focus.clearFocus()
                    search = Search(query.trim(), search.stickers)
                    retry++
                },
            )
        }
        if (busy) Text(stringResource(R.string.phoneCommon_loading))
        error?.let { Text(stringResource(it)) }
        result?.let { page ->
            if (page.items.isEmpty()) Text(stringResource(R.string.gifLibrary_empty))
            page.items.forEachIndexed { index, item ->
                key(index, item.url) {
                    GifLibraryRow(item, model, previews) {
                        model.placeLibraryGif(item.url, item.title)
                        onClose()
                    }
                }
            }
            if (search.page > 1 || page.more) {
                Row(horizontalArrangement = Arrangement.spacedBy(Spacing.sm)) {
                    GhostButton(stringResource(R.string.gifLibrary_previous), enabled = search.page > 1,
                        onClick = { search = search.copy(page = search.page - 1) })
                    GhostButton(stringResource(R.string.gifLibrary_next), enabled = page.more,
                        onClick = { search = search.copy(page = search.page + 1) })
                }
            }
        }
    }
}

@Composable
private fun GifLibraryRow(item: OnlineGif, model: EditorViewModel, previews: Semaphore, onAdd: () -> Unit) {
    var poster by remember(item.url) { mutableStateOf<Bitmap?>(null) }
    LaunchedEffect(item.url, item.poster) {
        previews.withPermit {
            for (url in listOfNotNull(item.poster, item.url).distinct()) {
                val bytes = model.gifPoster(url) ?: continue
                poster = withContext(Dispatchers.Default) { smallPoster(bytes) }
                if (poster != null) break
            }
        }
    }
    Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(Spacing.sm)) {
        poster?.let { bitmap ->
            Image(
                remember(bitmap) { bitmap.asImageBitmap() },
                contentDescription = item.title,
                modifier = Modifier.size(64.dp),
                contentScale = ContentScale.Fit,
            )
        }
        Text(item.title.ifBlank { "GIF" }, Modifier.weight(1f), maxLines = 2)
        GhostButton(stringResource(R.string.phoneTimeline_addMedia), onAdd, icon = ConcatIcons.Plus)
    }
}

private fun smallPoster(bytes: ByteArray): Bitmap? {
    val dimensions = BitmapFactory.Options().apply { inJustDecodeBounds = true }
    BitmapFactory.decodeByteArray(bytes, 0, bytes.size, dimensions)
    if (dimensions.outWidth !in 1..4096 || dimensions.outHeight !in 1..4096) return null
    val sample = BitmapFactory.Options().apply {
        inSampleSize = 1
        while (maxOf(dimensions.outWidth, dimensions.outHeight) / inSampleSize > 192) inSampleSize *= 2
    }
    return BitmapFactory.decodeByteArray(bytes, 0, bytes.size, sample)
}
