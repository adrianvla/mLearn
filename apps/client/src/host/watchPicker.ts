import { getDocumentAsync, type DocumentPickerAsset } from 'expo-document-picker';

export function pickWatchFile(
  subtitles: boolean,
  _cachedAsset: (directory: string, name: string) => DocumentPickerAsset | null,
) {
  return getDocumentAsync({
    type: subtitles ? '*/*' : 'video/*',
    copyToCacheDirectory: true,
    multiple: false,
  });
}
