import type { Said } from '@mlearn/texts';
/** Reader failures reach the learner as a few plain states with one action.
 * Native/library error text stays out of rendered copy.
 */
export type ReaderNotice = {
    readonly message: Said;
    readonly action: 'retry' | 'install' | 'update' | 'settings' | null;
};

export function noticeActionLabel(action: NonNullable<ReaderNotice['action']>) {
    switch (action) {
        case 'retry': return 'Retry';
        case 'install': return 'Install';
        case 'update': return 'Use installed version';
        case 'settings': return 'Settings';
    }
}

export const notices = {
    openFailed: { message: 'This source couldn’t be opened.', action: 'retry' },
    pagesFailed: { message: 'This page couldn’t be shown.', action: 'retry' },
    pictureFailed: { message: 'A picture couldn’t be shown.', action: 'retry' },
    pageTurnFailed: { message: 'The page didn’t change.', action: 'retry' },
    settingsFailed: { message: 'The page layout couldn’t be saved.', action: 'retry' },
    recognitionFailed: { message: 'Text recognition didn’t finish.', action: 'retry' },
    recognitionStopped: { message: 'Text recognition stopped.', action: 'retry' },
    recognitionNotInstalled: { message: 'Text recognition isn’t installed for this language.', action: 'install' },
    recognitionUnavailable: { message: 'Text recognition isn’t available on this device.', action: 'settings' },
    recognitionUnasked: { message: 'Couldn’t check whether text recognition is installed.', action: 'retry' },
    lookupFailed: { message: 'Words on this page couldn’t be looked up.', action: 'retry' },
    tooMuchText: { message: 'Too much text to look up at once. Select a smaller area.', action: null },
    languageUpdated: { message: 'Another version of this language package is installed.', action: 'update' },
    saveFailed: { message: 'Your reading position wasn’t saved.', action: 'retry' },
    railFailed: { message: 'The page rail couldn’t be saved.', action: 'retry' },
    contentsFailed: { message: 'Contents couldn’t be loaded.', action: 'retry' },
    correctionFailed: { message: 'The correction wasn’t saved.', action: 'retry' },
} as const satisfies Record<string, ReaderNotice>;
