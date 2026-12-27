package expo.modules.mlearnnative

import android.graphics.Paint
import android.graphics.Typeface
import android.graphics.fonts.Font
import android.graphics.fonts.FontFamily
import android.graphics.text.TextRunShaper
import android.icu.lang.UScript
import android.icu.util.ULocale
import android.os.Build
import androidx.annotation.RequiresApi
import com.facebook.react.common.assets.ReactFontManager
import java.util.Locale

/**
 * Letter shapes by language. React Native draws a text with one typeface and says no language, so the
 * typeface itself must hold the right font: the one the system takes for that language.
 */
internal object WritingFonts {
  private val weights = intArrayOf(400, 500, 600, 700)
  private val known = mutableMapOf<String, Boolean>()

  /** The name that asks React Native for the base font with the letter shapes of a writing, or null without a font for it. */
  @Synchronized fun family(base: String, tag: String): String? {
    val name = "mlearn-writing/$tag/$base"
    // Before Android 12 a system does not tell which font it takes for a language.
    val isDrawn = known.getOrPut(name) {
      if (Build.VERSION.SDK_INT < Build.VERSION_CODES.S) return@getOrPut false
      val typeface = typeface(base, tag) ?: return@getOrPut false
      ReactFontManager.getInstance().addCustomFont(name, typeface)
      true
    }
    return if (isDrawn) name else null
  }

  @RequiresApi(Build.VERSION_CODES.S)
  private fun typeface(base: String, tag: String): Typeface? {
    val locale = Locale.forLanguageTag(tag)
    val letters = letters(tag)
    if (letters.isEmpty()) return null
    val latin = weights.map { font("a", paint(base, it, locale)) }
    val shapes = mutableListOf<List<Font>>()
    for (letter in letters) {
      val fonts = weights.map { font(letter, paint(base, it, locale)) }
      val regular = fonts.first() ?: return null
      if (regular.file == latin.first()?.file) continue
      if (!isFor(regular, locale)) return null
      if (shapes.none { it.first().file == regular.file && it.first().ttcIndex == regular.ttcIndex }) {
        shapes += fonts.filterNotNull()
      }
    }
    val own = family(latin.filterNotNull()) ?: return null
    val builder = Typeface.CustomFallbackBuilder(own)
    for (fonts in shapes.take(Typeface.CustomFallbackBuilder.getMaxCustomFallbackCount() - 1)) {
      family(fonts)?.let(builder::addCustomFallback)
    }
    return builder.setSystemFallback("sans-serif").build()
  }

  private fun paint(base: String, weight: Int, locale: Locale) = Paint().apply {
    typeface = Typeface.create(Typeface.create(base, Typeface.NORMAL), weight, false)
    textLocale = locale
  }

  /** The font that draws a letter. A box for a missing letter is glyph 0. */
  @RequiresApi(Build.VERSION_CODES.S)
  private fun font(letter: String, paint: Paint): Font? {
    val glyphs = TextRunShaper.shapeTextRun(letter, 0, letter.length, 0, letter.length, 0f, 0f, false, paint)
    return if (glyphs.glyphCount() > 0 && glyphs.getGlyphId(0) != 0) glyphs.getFont(0) else null
  }

  /** The system falls back to any font that has the letter, so the font itself must be for the language. */
  @RequiresApi(Build.VERSION_CODES.S)
  private fun isFor(font: Font, locale: Locale): Boolean {
    fun written(one: Locale) = ULocale.addLikelySubtags(ULocale.forLocale(one)).let { it.language to it.script }
    val locales = font.localeList
    return locales.isEmpty || (0 until locales.size()).any { written(locales[it]) == written(locale) }
  }

  /** A typical letter of each script the language is written in. A language the system does not know has none. */
  private fun letters(tag: String): List<String> {
    val scripts: IntArray? = UScript.getCode(ULocale.forLanguageTag(tag))
    return scripts?.map { UScript.getSampleString(it) }.orEmpty().filter { it.isNotEmpty() }
  }

  /** One font for each weight: a family refuses two of the same. */
  @RequiresApi(Build.VERSION_CODES.S)
  private fun family(fonts: List<Font>): FontFamily? {
    val each = fonts.distinctBy { it.style.weight to it.style.slant }
    val builder = FontFamily.Builder(each.firstOrNull() ?: return null)
    each.drop(1).forEach(builder::addFont)
    return builder.build()
  }
}
