import type { pickWatchFile as pickFromFiles } from './watchPicker';

// Only the mobile CI build resolves this module. Each file is a disposable
// picker cache copy. The host moves it on selection, so the English → Japanese
// order survives the restart in player-ios.yaml without app state or counters.
export const pickWatchFile: typeof pickFromFiles = async (subtitles, cachedAsset) => {
  const extension = subtitles ? 'srt' : 'mp4';
  for (const source of ['m01-watch', 'm01-japanese']) {
    const asset = cachedAsset('maestro-watch', `${source}.${extension}`);
    if (asset) return { canceled: false, assets: [asset] };
  }
  throw new Error(`Missing Maestro Watch fixture: ${extension}`);
};
