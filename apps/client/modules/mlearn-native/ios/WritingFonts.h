#import <Foundation/Foundation.h>

/// Family names that start with this ask for the letter shapes of a writing: the tag follows, then
/// a slash and the family that draws everything else.
FOUNDATION_EXPORT NSString *const _Nonnull MlearnWritingPrefix;

/// React Native asks for a family it does not know. From now on such a name gets its font.
FOUNDATION_EXPORT void MlearnInstallWritingFonts(void);
