// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Jareer Abdullah

package app.concat.editor.export

import org.junit.Assert.assertEquals
import org.junit.Test

class ExportResolutionTest {
    @Test fun restored4kMatchesTheBadgeAndExportInBothOrientations() {
        val side = savedSide(2160)
        assertEquals(2160, side)
        assertEquals("4K", resolutionLabel(1920, 1080, side))
        assertEquals(3840 to 2160, outputSize(1920, 1080, side))
        assertEquals("4K", resolutionLabel(720, 1280, side))
        assertEquals(2160 to 3840, outputSize(720, 1280, side))
        assertEquals(2160 to 3840, outputSize(0, 0, side))
    }

    @Test fun nonWidescreenProjectsKeepTheirShapeAndEvenDimensions() {
        assertEquals(2160 to 2160, outputSize(1080, 1080, 2160))
        assertEquals("2160p", resolutionLabel(1080, 1080, 2160))
        assertEquals("1440p", resolutionLabel(4, 5, 1440))
        assertEquals("2K", resolutionLabel(16, 9, 1440))
        assertEquals(2160 to 2700, outputSize(4, 5, 2160))
        assertEquals(3842 to 2160, outputSize(3841, 2160, 2160))
    }

    @Test fun invalidSettingsAndFullHdKeepTheExistingDefault() {
        assertEquals(1080, savedSide(9999))
        assertEquals("1080p", resolutionLabel(3840, 2160, savedSide(1080)))
        val plan = encoderPlan(1080, 30.0) { _, _ -> error("no high-resolution check for Full HD") }
        assertEquals(EncoderPlan("h264", null), plan)
    }

    @Test fun fourKUsesHevcFirstAndCanAlsoUseAvc() {
        assertEquals("hevc", encoderPlan(2160, 30.0) { _, _ -> true }.codec)
        assertEquals("h264", encoderPlan(2160, 30.0) { codec, _ -> codec == "h264" }.codec)
        assertEquals("h264", encoderPlan(1440, 30.0) { _, _ -> true }.codec)
    }

    @Test fun unsupportedHighRateStopsAndOffersFourKAtThirtyIfAvailable() {
        val plan = encoderPlan(2160, 59.94) { codec, fps -> codec == "h264" && fps <= 30.0 }
        assertEquals(EncoderPlan(null, 2160), plan)
        // If a chip advertises 60 fps but the live job fails, the same retry is useful.
        assertEquals(EncoderPlan("hevc", 2160), encoderPlan(2160, 60.0) { _, _ -> true })
    }

    @Test fun anUnsupportedFormatNeverStartsAtALowerResolution() {
        assertEquals(EncoderPlan(null, 1080), encoderPlan(2160, 60.0) { _, _ -> false })
        assertEquals(EncoderPlan(null, 1080), encoderPlan(2160, 30.0) { _, _ -> false })
    }
}
