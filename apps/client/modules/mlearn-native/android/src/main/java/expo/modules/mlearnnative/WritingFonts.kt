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
  private val known = mutableMapOf<String, Shapes>()

  internal enum class Shapes { BASE, FOUND, UNKNOWN }

  /** The name that asks React Native for the base font with the letter shapes of a writing, or null if nobody can say
   * in whose shapes this system draws it. */
  @Synchronized fun family(base: String, tag: String): String? {
    val name = "mlearn-writing/$tag/$base"
    val shapes = known.getOrPut(name) {
      shapes(letters(tag), { isOwn(it, base) }) {
        // Before Android 12 a system does not tell which font it takes for a language.
        val typeface = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) typeface(base, tag) else null
        typeface?.let { ReactFontManager.getInstance().addCustomFont(name, it) }
        typeface != null
      }
    }
    return when (shapes) {
      Shapes.BASE -> base
      Shapes.FOUND -> name
      Shapes.UNKNOWN -> null
    }
  }

  /** Letters the base font has itself look the same in every language, so there is no other font to find. */
  internal fun shapes(letters: List<String>, isOwn: (String) -> Boolean, find: () -> Boolean): Shapes = when {
    letters.isEmpty() -> Shapes.UNKNOWN
    letters.all(isOwn) -> Shapes.BASE
    find() -> Shapes.FOUND
    else -> Shapes.UNKNOWN
  }

  /** `Paint.hasGlyph` counts the fonts the system falls back to. Those are the same for every base font, so a letter that
   * is as wide in a base font of another design comes from them. */
  private fun isOwn(letter: String, base: String): Boolean {
    fun width(family: String) = Paint().apply {
      textSize = 1000f
      typeface = Typeface.create(family, Typeface.NORMAL)
    }.measureText(letter)
    return width(base) != width("monospace")
  }

  @RequiresApi(Build.VERSION_CODES.S)
  private fun typeface(base: String, tag: String): Typeface? {
    val locale = Locale.forLanguageTag(tag)
    val latin = weights.map { font("a", paint(base, it, locale)) }
    val shapes = mutableListOf<List<Font>>()
    for (letter in letters(tag)) {
      val fonts = weights.map { font(letter, paint(base, it, locale)) }
      val regular = fonts.first() ?: return null
      if (isSame(regular, latin.first())) continue
      if (!isFor(regular, locale)) return null
      if (shapes.none { isSame(it.first(), regular) }) {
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

  /** A font without a file is only the same as itself. */
  @RequiresApi(Build.VERSION_CODES.S)
  private fun isSame(one: Font, other: Font?): Boolean =
    one == other || one.file != null && one.file == other?.file && one.ttcIndex == other?.ttcIndex

  /** The system falls back to any font that has the letter, so the font itself must say that it is for the language, or
   * for every language in this script. */
  @RequiresApi(Build.VERSION_CODES.S)
  private fun isFor(font: Font, locale: Locale): Boolean {
    fun likely(one: Locale) = ULocale.addLikelySubtags(ULocale.forLocale(one))
    val wanted = likely(locale)
    val locales = font.localeList
    return (0 until locales.size()).map { locales[it] }.any {
      it.script == wanted.script && it.language.isEmpty() ||
        likely(it).run { language == wanted.language && script == wanted.script }
    }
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
