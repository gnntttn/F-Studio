// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Jareer Abdullah

package app.concat.editor.export

/** The short sides the export sheet offers. */
val EXPORT_SIDES = listOf(480, 720, 1080, 1440, 2160)

internal fun savedSide(side: Int): Int = side.takeIf { it in EXPORT_SIDES } ?: 1080

/** Keep the timeline's shape, with the selected short side and two even dimensions. */
internal fun outputSize(width: Int, height: Int, shortSide: Int): Pair<Int, Int> {
    // When the timeline has no usable shape, use the phone's usual portrait shape.
    if (width <= 0 || height <= 0) return outputSize(9, 16, shortSide)
    val scale = shortSide.toDouble() / minOf(width, height)
    fun even(v: Double) = (Math.round(v / 2) * 2).toInt().coerceAtLeast(2)
    return even(width * scale) to even(height * scale)
}

/** The preset name fits widescreen in either orientation. A square 2160×2160 isn't UHD. */
internal fun resolutionLabel(width: Int, height: Int, shortSide: Int): String {
    val (w, h) = outputSize(width, height, shortSide)
    return when {
        shortSide == 2160 && maxOf(w, h) == 3840 -> "4K"
        shortSide == 1440 && maxOf(w, h) == 2560 -> "2K"
        else -> "${shortSide}p"
    }
}

internal data class EncoderPlan(val codec: String?, val retrySide: Int?)

/** Only the requested format can start. A retry is a separate, user-confirmed export at 30 fps. */
internal fun encoderPlan(shortSide: Int, fps: Double, supports: (String, Double) -> Boolean): EncoderPlan {
    if (shortSide <= 1080) return EncoderPlan("h264", null)
    val codecs = if (shortSide >= 2160) listOf("hevc", "h264") else listOf("h264", "hevc")
    val codec = codecs.firstOrNull { supports(it, fps) }
    val retrySide = if (fps > 30.0 && codecs.any { supports(it, 30.0) }) shortSide else 1080
    return EncoderPlan(codec, retrySide)
}
