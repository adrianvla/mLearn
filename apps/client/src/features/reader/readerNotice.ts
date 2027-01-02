import { text, type Said } from '@mlearn/texts';

/** Reader failures reach the learner as a few plain states with one action.
 * Native/library error text stays out of rendered copy.
 */
export type ReaderNotice = {
    readonly message: Said;
    readonly action: 'retry' | 'install' | 'update' | 'settings' | null;
};

export function noticeActionLabel(action: NonNullable<ReaderNotice['action']>) {
    switch (action) {
        case 'retry': return text('action.retry');
        case 'install': return text('action.install');
        case 'update': return text('reader.useInstalled');
        case 'settings': return text('place.settings');
    }
}

export const notices = {
    openFailed: { message: text('source.notOpened'), action: 'retry' },
    pagesFailed: { message: text('reader.pageLost'), action: 'retry' },
    pictureFailed: { message: text('reader.pictureLost'), action: 'retry' },
    pageTurnFailed: { message: text('reader.pageNotTurned'), action: 'retry' },
    settingsFailed: { message: text('reader.layoutNotSaved'), action: 'retry' },
    recognitionFailed: { message: text('reader.recognitionFailed'), action: 'retry' },
    recognitionStopped: { message: text('reader.recognitionStopped'), action: 'retry' },
    recognitionNotInstalled: { message: text('reader.recognitionNotInstalled'), action: 'install' },
    recognitionUnavailable: { message: text('reader.recognitionUnavailable'), action: 'settings' },
    recognitionUnasked: { message: text('reader.recognitionUnasked'), action: 'retry' },
    lookupFailed: { message: text('reader.lookUpFailed'), action: 'retry' },
    tooMuchText: { message: text('reader.tooMuchText'), action: null },
    languageUpdated: { message: text('reader.languageUpdated'), action: 'update' },
    saveFailed: { message: text('reader.positionNotSaved'), action: 'retry' },
    railFailed: { message: text('reader.railNotSaved'), action: 'retry' },
    markFailed: { message: text('settings.changeNotSaved'), action: 'retry' },
    contentsFailed: { message: text('reader.contentsLost'), action: 'retry' },
    correctionFailed: { message: text('reader.correctionNotSaved'), action: 'retry' },
} as const satisfies Record<string, ReaderNotice>;
