// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Jareer Abdullah

package app.concat.editor.ui.projects

import android.app.Application
import android.graphics.BitmapFactory
import android.net.Uri
import android.provider.OpenableColumns
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.PickVisualMediaRequest
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.layout.Row
import androidx.compose.material3.TextButton
import androidx.compose.material3.Button
import androidx.compose.material3.OutlinedTextField
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.IntSize
import androidx.compose.runtime.produceState
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.runtime.saveable.rememberSaveable
import kotlinx.coroutines.delay
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.lazy.grid.items
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewModelScope
import androidx.lifecycle.viewmodel.compose.viewModel
import app.concat.editor.R
import app.concat.editor.api.TemplateCard
import app.concat.editor.concat
import app.concat.editor.ui.theme.ConcatColors
import app.concat.editor.ui.theme.ConcatType
import app.concat.editor.ui.theme.Spacing
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import java.io.File
import java.io.IOException

data class TemplatesUi(
    val loading: Boolean = true,
    val templates: List<TemplateCard> = emptyList(),
    /** The template a project is being made from. */
    val making: String? = null,
    val message: String? = null,
)

/**
 * The template library: the same templates the window's Templates tab
 * shows. Using one asks for a file per slot, in the slots' order, and makes
 * a new project from the template with them.
 */
class TemplatesViewModel(application: Application) : AndroidViewModel(application) {
    private val app = application.concat
    private val _ui = MutableStateFlow(TemplatesUi())
    val ui: StateFlow<TemplatesUi> = _ui

    private var refreshed = false

    fun load() {
        viewModelScope.launch {
            val templates = runCatching { app.api.templates() }
            _ui.update {
                it.copy(loading = false, templates = templates.getOrDefault(emptyList()), message = templates.exceptionOrNull()?.message)
            }
            if (!refreshed && templates.isSuccess) {
                refreshed = true
                withContext(Dispatchers.IO) { app.api.engine.refreshTemplates() }
                runCatching { app.api.templates() }.onSuccess { rows ->
                    _ui.update { it.copy(templates = rows) }
                }
            }
        }
    }

    fun transfer(uri: Uri, exportPath: String?) {
        val resolver = getApplication<Application>().contentResolver
        viewModelScope.launch {
            try {
                withContext(Dispatchers.IO) {
                    if (exportPath != null) {
                        val bytes = app.api.engine.exportRecipe(exportPath).toByteArray()
                        val stream = resolver.openOutputStream(uri, "wt") ?: throw IOException()
                        stream.use { it.write(bytes) }
                    } else {
                        val stream = resolver.openInputStream(uri) ?: throw IOException()
                        val data = ByteArray(8193)
                        var used = 0
                        stream.use {
                            while (used < data.size) {
                                val n = it.read(data, used, data.size - used)
                                if (n <= 0) break
                                used += n
                            }
                        }
                        app.api.engine.importRecipe(data.copyOf(used))
                    }
                }
                if (exportPath == null) load()
            } catch (error: CancellationException) {
                throw error
            } catch (error: Exception) {
                _ui.update { it.copy(message = error.message ?: ".cutzi-template") }
            }
        }
    }

    fun dismissMessage() = _ui.update { it.copy(message = null) }

    /** [template] made into a new project with [picked] in its slots, in order; [onOpen] gets the project. */
    fun use(template: TemplateCard, picked: List<Uri>, onOpen: (String) -> Unit) {
        if (_ui.value.making != null || (picked.isEmpty() && template.slots.isNotEmpty())) return
        val context = getApplication<Application>()
        if (picked.size != template.slots.size) {
            _ui.update { it.copy(message = context.getString(R.string.phoneTemplates_needsFiles, template.slots.size, picked.size)) }
            return
        }
        _ui.update { it.copy(making = template.path) }
        viewModelScope.launch {
            try {
                val files = withContext(Dispatchers.IO) { picked.map { copyIn(it) } }
                val path = app.api.useTemplate(
                    template.path, app.projectsDir.absolutePath, template.name,
                    template.slots.zip(files).map { (slot, file) -> slot.mediaId to file.absolutePath },
                )
                app.api.close(path, save = true)
                _ui.update { it.copy(making = null) }
                onOpen(path)
            } catch (error: CancellationException) {
                throw error
            } catch (error: Exception) {
                _ui.update { it.copy(making = null, message = error.message) }
            }
        }
    }

    private fun copyIn(uri: Uri): File {
        val resolver = getApplication<Application>().contentResolver
        var name = "picked-${System.currentTimeMillis()}"
        resolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)?.use {
            if (it.moveToFirst()) name = it.getString(0) ?: name
        }
        val target = File(app.mediaDir, "${java.util.UUID.randomUUID()}-${name.replace('/', '_')}")
        val input = resolver.openInputStream(uri) ?: throw IOException("The provider would not open $uri")
        input.use { stream -> target.outputStream().use { stream.copyTo(it, 1 shl 20) } }
        return target
    }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun TemplatesSheet(onDismiss: () -> Unit, onOpen: (String) -> Unit, model: TemplatesViewModel = viewModel()) {
    val ui by model.ui.collectAsStateWithLifecycle()
    LaunchedEffect(Unit) { model.load() }
    var usingPath by rememberSaveable { mutableStateOf<String?>(null) }
    var selected by rememberSaveable { mutableStateOf<String?>(null) }
    var query by rememberSaveable { mutableStateOf("") }
    val using = ui.templates.find { it.path == usingPath }
    val context = LocalContext.current
    val prefs = remember(context) { context.getSharedPreferences("template-stars", 0) }
    var stars by remember { mutableStateOf(prefs.getStringSet("paths", emptySet()).orEmpty().toSet()) }
    var starredOnly by rememberSaveable { mutableStateOf(false) }
    var exportPath by rememberSaveable { mutableStateOf<String?>(null) }
    val importPicker = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { uri ->
        if (uri != null) model.transfer(uri, null)
    }
    val exportPicker = rememberLauncherForActivityResult(ActivityResultContracts.CreateDocument("application/octet-stream")) { uri ->
        val path = exportPath
        if (uri != null && path != null) model.transfer(uri, path)
        exportPath = null
    }
    val visible = ui.templates.map { template ->
        val label = when (template.path.split(':').takeIf { it.size == 3 && it.first() == "cutzi" }?.last()) {
            "cinematic-memories" -> R.string.catalogue_cinematicMemories
            "beat-sync" -> R.string.catalogue_beatSync
            "match-day" -> R.string.catalogue_matchDay
            "arcade-rush" -> R.string.catalogue_arcadeRush
            "love-story" -> R.string.catalogue_loveStory
            "midnight" -> R.string.catalogue_midnight
            "birthday-pop" -> R.string.catalogue_birthdayPop
            "postcards" -> R.string.catalogue_postcards
            "city-lights" -> R.string.catalogue_cityLights
            "before-and-after" -> R.string.catalogue_beforeAndAfter
            "runway" -> R.string.catalogue_runway
            "golden-hour" -> R.string.catalogue_goldenHour
            "road-trip" -> R.string.catalogue_roadTrip
            "time-capsule" -> R.string.catalogue_timeCapsule
            "studio-reveal" -> R.string.catalogue_studioReveal
            "white-flash" -> R.string.catalogue_whiteFlash
            "fast-lane" -> R.string.catalogue_fastLane
            "sunday-morning" -> R.string.catalogue_sundayMorning
            "travel-diary" -> R.string.catalogue_travelDiary
            "night-in-motion" -> R.string.catalogue_nightInMotion
            else -> null
        }
        if (label != null) template.copy(name = context.getString(label)) else template
    }.filter {
        (!starredOnly || it.path in stars) && it.name.contains(query.trim(), ignoreCase = true)
    }
    // Pictures for a template of pictures only, any file for one with a sound slot.
    val pickVisual = rememberLauncherForActivityResult(ActivityResultContracts.PickMultipleVisualMedia(20)) { uris ->
        using?.let { model.use(it, uris, onOpen) }
    }
    val pickOneVisual = rememberLauncherForActivityResult(ActivityResultContracts.PickVisualMedia()) { uri ->
        using?.let { model.use(it, listOfNotNull(uri), onOpen) }
    }
    val pickFiles = rememberLauncherForActivityResult(ActivityResultContracts.OpenMultipleDocuments()) { uris ->
        using?.let { model.use(it, uris, onOpen) }
    }

    ModalBottomSheet(onDismissRequest = onDismiss, containerColor = ConcatColors.launchPanel) {
        Column(Modifier.fillMaxWidth().navigationBarsPadding().padding(horizontal = Spacing.lg)) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Text(stringResource(R.string.mediaPane_templates), style = ConcatType.title, color = ConcatColors.fg, modifier = Modifier.weight(1f))
                TextButton(onClick = { starredOnly = !starredOnly }) {
                    Text(if (starredOnly) "★" else "☆", color = ConcatColors.accent)
                }
                TextButton(enabled = ui.making == null, onClick = { importPicker.launch(arrayOf("*/*")) }) {
                    Text(stringResource(R.string.mediaPane_import), color = ConcatColors.accent)
                }
            }
            OutlinedTextField(
                value = query,
                onValueChange = { query = it },
                modifier = Modifier.fillMaxWidth(),
                singleLine = true,
                label = { Text(stringResource(R.string.phoneCommon_search)) },
            )
            if (ui.making != null) LinearProgressIndicator(Modifier.fillMaxWidth().padding(vertical = Spacing.sm), color = ConcatColors.accent)
            ui.message?.let {
                Text(it, style = ConcatType.body, color = ConcatColors.fgMuted, modifier = Modifier.padding(vertical = Spacing.sm).clickable { model.dismissMessage() })
            }
            when {
                ui.loading -> Text(stringResource(R.string.phoneCommon_loading), style = ConcatType.body, color = ConcatColors.fgMuted, modifier = Modifier.padding(vertical = Spacing.xl))
                ui.templates.isEmpty() -> Text(
                    stringResource(R.string.phoneTemplates_none),
                    style = ConcatType.body,
                    color = ConcatColors.fgMuted,
                    modifier = Modifier.padding(vertical = Spacing.xl),
                )
                else -> LazyVerticalGrid(
                    columns = GridCells.Fixed(2),
                    modifier = Modifier.fillMaxWidth().heightIn(max = 520.dp).padding(vertical = Spacing.md),
                    horizontalArrangement = Arrangement.spacedBy(Spacing.md),
                    verticalArrangement = Arrangement.spacedBy(Spacing.md),
                ) {
                    items(visible, key = { it.path }) { template ->
                        TemplateTile(template, enabled = ui.making == null, active = selected == template.path,
                            starred = template.path in stars,
                            onStar = {
                                stars = if (template.path in stars) stars - template.path else stars + template.path
                                prefs.edit().putStringSet("paths", stars).apply()
                            },
                            onExport = {
                                exportPath = template.path
                                exportPicker.launch("Cutzi.cutzi-template")
                            },
                            onPreview = { selected = if (selected == template.path) null else template.path }) {
                            usingPath = template.path
                            val visual = template.slots.all { it.kind == "video" || it.kind == "image" }
                            when {
                                template.slots.isEmpty() -> model.use(template, emptyList(), onOpen)
                                visual && template.slots.size == 1 ->
                                    pickOneVisual.launch(PickVisualMediaRequest(ActivityResultContracts.PickVisualMedia.ImageAndVideo))
                                visual -> pickVisual.launch(PickVisualMediaRequest(ActivityResultContracts.PickVisualMedia.ImageAndVideo))
                                else -> pickFiles.launch(arrayOf("video/*", "image/*", "audio/*"))
                            }
                        }
                    }
                }
            }
        }
    }
}

@Composable
private fun TemplateTile(
    template: TemplateCard,
    enabled: Boolean,
    active: Boolean,
    starred: Boolean,
    onStar: () -> Unit,
    onExport: () -> Unit,
    onPreview: () -> Unit,
    onUse: () -> Unit,
) {
    val kind = template.path.takeIf { it.startsWith("cutzi:") }?.split(':')?.getOrNull(1)
    val context = LocalContext.current
    val strip by produceState<ImageBitmap?>(null, kind) {
        if (kind != null && kind.matches(Regex("[a-z-]+"))) {
            value = withContext(Dispatchers.IO) {
                runCatching {
                    context.assets.open("preview-$kind.jpg").use { BitmapFactory.decodeStream(it)?.asImageBitmap() }
                }.getOrNull()
            }
        }
    }
    var cell by remember(kind) { mutableStateOf(5) }
    LaunchedEffect(active, kind) {
        if (active && kind != null) {
            cell = 0
            while (true) {
                delay(100)
                cell = (cell + 1) % 16
            }
        } else cell = 5
    }
    val poster = remember(template.poster) { template.poster?.let { BitmapFactory.decodeFile(it)?.asImageBitmap() } }
    Column(Modifier.clip(RoundedCornerShape(12.dp)).clickable(enabled = enabled, onClick = if (kind != null) onPreview else onUse)) {
        val ratio = if (template.width > 0 && template.height > 0) template.width.toFloat() / template.height else 9f / 16f
        val frame = Modifier.fillMaxWidth().aspectRatio(ratio.coerceIn(0.5f, 1.8f)).clip(RoundedCornerShape(12.dp))
            .border(1.dp, ConcatColors.line, RoundedCornerShape(12.dp))
        val image = strip
        if (kind != null) {
            Canvas(Modifier.fillMaxWidth().aspectRatio(1f).clip(RoundedCornerShape(12.dp)).background(ConcatColors.launchRaised)) {
                if (image != null) {
                    drawImage(
                        image, srcOffset = IntOffset(cell % 4 * 160, cell / 4 * 160),
                        srcSize = IntSize(160, 160), dstSize = IntSize(size.width.toInt(), size.height.toInt()),
                    )
                }
            }
        } else if (poster != null) {
            Image(poster, contentDescription = null, modifier = frame, contentScale = ContentScale.Crop)
        } else {
            Box(frame.background(ConcatColors.launchRaised), contentAlignment = Alignment.Center) {}
        }
        if (kind != null) {
            val duration = template.slots.sumOf { it.seconds }
            Text("${template.width} × ${template.height}  ·  ${"%.1f".format(duration)} s", style = ConcatType.caption, color = ConcatColors.fgMuted)
        }
        Text(template.name, style = ConcatType.label, color = ConcatColors.fg, maxLines = 1, modifier = Modifier.padding(top = 6.dp))
        Text(
            if (template.slots.size == 1) stringResource(R.string.phoneTemplates_oneSlot)
            else stringResource(R.string.phoneTemplates_slots, template.slots.size),
            style = ConcatType.caption,
            color = ConcatColors.fgDim,
        )
        Row(verticalAlignment = Alignment.CenterVertically) {
            TextButton(onClick = onStar) { Text(if (starred) "★" else "☆", color = ConcatColors.accent) }
            if (kind != null) {
                TextButton(onClick = onExport, enabled = enabled) {
                    Text(stringResource(R.string.common_export), color = ConcatColors.fgMuted)
                }
            }
        }
        if (kind != null) {
            Button(onClick = onUse, enabled = enabled, modifier = Modifier.fillMaxWidth()) {
                Text(stringResource(R.string.mediaPane_useTemplate))
            }
        }
    }
}
