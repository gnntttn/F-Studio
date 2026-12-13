// SPDX-License-Identifier: AGPL-3.0-or-later
package app.concat.editor.ui.editor

import android.graphics.BitmapFactory
import android.util.LruCache
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.produceState
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import app.concat.editor.api.PackageInfo
import java.io.IOException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

// Keep about 4 MiB of decoded 180px square previews across both shelves.
private val previews = LruCache<String, ImageBitmap>(32)

@Composable
internal fun PackagePreview(pkg: PackageInfo) = key(pkg.id) {
    val assets = LocalContext.current.assets
    val image by produceState(previews.get(pkg.id), pkg.id) {
        if (value == null && pkg.kind != "audio" && '/' !in pkg.id && '\\' !in pkg.id) {
            value = withContext(Dispatchers.IO) {
                try {
                    assets.open("${pkg.id}.jpg").use { input ->
                        val options = BitmapFactory.Options().apply { inSampleSize = 2 }
                        BitmapFactory.decodeStream(input, null, options)?.asImageBitmap()
                            ?.also { previews.put(pkg.id, it) }
                    }
                } catch (_: IOException) {
                    null
                }
            }
        }
    }
    val preview = image
    if (preview != null) {
        Image(preview, null, Modifier.fillMaxSize(), contentScale = ContentScale.Crop)
    } else {
        val hue = (pkg.id.hashCode() and 255) * 360f / 256f
        Box(Modifier.fillMaxSize().background(Color.hsv(hue, 0.55f, 0.5f)), contentAlignment = Alignment.Center) {
            Text(pkg.name.take(2), color = Color.White)
        }
    }
}
