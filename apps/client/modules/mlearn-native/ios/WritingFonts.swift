import CoreText
import Foundation

enum WritingFonts {
  /// The name that asks React Native for the base font with the letter shapes of a writing. Nothing if no font of
  /// the system is for that language.
  static func family(base: String, tag: String) -> String? {
    hasFont(for: tag) ? MlearnWritingPrefix + tag + "/" + base : nil
  }

  private static let lock = NSLock()
  private static var known: [String: Bool] = [:]

  private static func hasFont(for tag: String) -> Bool {
    lock.lock()
    defer { lock.unlock() }
    if let answer = known[tag] { return answer }
    let wanted = written(tag)
    let base = CTFontCreateUIFontForLanguage(.system, 12, tag as CFString)
    let list = base.flatMap { CTFontCopyDefaultCascadeListForLanguages($0, [tag] as CFArray) as? [CTFontDescriptor] } ?? []
    let fonts = (base.map { [$0] } ?? []) + list.map { CTFontCreateWithFontDescriptor($0, 12, nil) }
    let answer = fonts.contains { font in
      (CTFontCopySupportedLanguages(font) as? [String] ?? []).contains { written($0) == wanted }
    }
    known[tag] = answer
    return answer
  }

  /// The language and its script. A region alone needs no font of its own.
  private static func written(_ tag: String) -> String {
    let full = Locale.Language(identifier: Locale.Language(identifier: tag).maximalIdentifier)
    return [full.languageCode?.identifier, full.script?.identifier].compactMap { $0 }.joined(separator: "-")
  }
}
