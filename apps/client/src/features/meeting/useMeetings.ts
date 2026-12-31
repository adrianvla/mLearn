import { useEffect, useRef } from 'react';
import { AppState } from 'react-native';
import type { MeetingReport } from '@mlearn/contracts';
import type { RuntimeClient } from '@mlearn/runtime-client';
import { MeetingRecorder } from './recorder';

/** Meetings that could not be saved yet. A later one tries them again. */
const WAITING = 64;

/** Records what this screen shows until it closes or the app goes to the background. */
export function useMeetings(client: RuntimeClient | null): MeetingRecorder {
    const current = useRef(client);
    current.current = client;
    const recorder = useRef<MeetingRecorder>(undefined);
    if (!recorder.current) {
        let waiting: { readonly meeting: MeetingReport; readonly over: boolean }[] = [];
        let sending: Promise<void> = Promise.resolve();
        recorder.current = new MeetingRecorder((prepared, command, over) => {
            const active = current.current;
            if (!active) return command;
            const meeting = active.prepareMeeting(prepared, command);
            // What was still to be sent of the same meeting is part of this.
            waiting = [...waiting.filter(value => value.meeting.commandId !== meeting.commandId), { meeting, over }].slice(-WAITING);
            sending = sending.then(async () => {
                for (const next of [...waiting]) {
                    // The command names the meeting, so one that did arrive is not counted twice.
                    const saved = await (next.over ? active.meet(next.meeting) : active.keepMeeting(next.meeting)).then(() => true, () => false);
                    // One that is refused, such as after its language was removed, does not hold up the others.
                    if (saved) waiting = waiting.filter(value => value !== next);
                }
            });
            return meeting.commandId;
        }, Date.now, (run, ms) => { setTimeout(run, ms); });
    }
    const value = recorder.current;
    useEffect(() => {
        value.resume();
        const background = AppState.addEventListener('change', state => {
            if (state === 'active') value.resume();
            else value.pause();
        });
        return () => { background.remove(); value.pause(); };
    }, [value]);
    return value;
}
