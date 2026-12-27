package expo.modules.mlearnnative

import expo.modules.mlearnnative.WritingFonts.Shapes
import org.junit.Assert.assertEquals
import org.junit.Test

class WritingFontsTest {
  private val latin: (String) -> Boolean = { it.single() in 'A'..'z' }

  @Test fun lettersOfTheBaseFontCountAsDrawnOnASystemThatTellsNothing() {
    assertEquals(Shapes.BASE, WritingFonts.shapes(listOf("L"), latin) { false })
  }

  @Test fun otherLettersNeedAFontTheSystemNames() {
    assertEquals(Shapes.UNKNOWN, WritingFonts.shapes(listOf("L", "\u76f4"), latin) { false })
    assertEquals(Shapes.FOUND, WritingFonts.shapes(listOf("\u3042", "\u76f4"), latin) { true })
  }

  @Test fun aLanguageWithoutKnownLettersIsNotClaimed() {
    assertEquals(Shapes.UNKNOWN, WritingFonts.shapes(emptyList(), latin) { true })
  }
}
