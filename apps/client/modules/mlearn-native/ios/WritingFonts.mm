#import "WritingFonts.h"

#import <CoreText/CoreText.h>
#import <UIKit/UIKit.h>
#import <react/renderer/textlayoutmanager/RCTFontUtils.h>

NSString *const MlearnWritingPrefix = @"mlearn-writing/";

static UIFont *WritingFont(const RCTFontProperties &wanted)
{
  if (![wanted.family hasPrefix:MlearnWritingPrefix]) {
    return nil;
  }
  NSString *rest = [wanted.family substringFromIndex:MlearnWritingPrefix.length];
  NSRange slash = [rest rangeOfString:@"/"];
  if (slash.location == NSNotFound) {
    return nil;
  }
  NSString *tag = [rest substringToIndex:slash.location];
  // The font the text role would have without a writing, with its weight and size.
  RCTFontProperties plain = wanted;
  plain.family = [rest substringFromIndex:NSMaxRange(slash)];
  UIFont *font = RCTFontWithFontProperties(plain);
  // What this font does not have itself comes from the fonts the system lists for the language.
  NSArray *cascade = CFBridgingRelease(
      CTFontCopyDefaultCascadeListForLanguages((__bridge CTFontRef)font, (__bridge CFArrayRef) @[ tag ]));
  if (cascade == nil) {
    return font;
  }
  UIFontDescriptor *descriptor =
      [font.fontDescriptor fontDescriptorByAddingAttributes:@{UIFontDescriptorCascadeListAttribute : cascade}];
  return [UIFont fontWithDescriptor:descriptor size:font.pointSize];
}

void MlearnInstallWritingFonts(void)
{
  // It keeps every font it made, by family, size and weight.
  RCTSetDefaultFontResolver(^UIFont *(const RCTFontProperties &wanted) {
    return WritingFont(wanted);
  });
}
