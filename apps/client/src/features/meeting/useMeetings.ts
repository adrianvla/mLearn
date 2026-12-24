import { useEffect, useRef } from 'react';
import { AppState } from 'react-native';
import type { Meeting } from '@mlearn/contracts';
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
        let waiting: Meeting[] = [];
        let sending: Promise<void> = Promise.resolve();
        recorder.current = new MeetingRecorder(prepared => {
            const active = current.current;
            if (!active) return;
            waiting = [...waiting, active.prepareMeeting(prepared)].slice(-WAITING);
            sending = sending.then(async () => {
                for (const meeting of [...waiting]) {
                    // The command names the meeting, so one that did arrive is not counted twice.
                    const saved = await active.meet(meeting).then(() => true, () => false);
                    // One that is refused, such as after its language was removed, does not hold up the others.
                    if (saved) waiting = waiting.filter(value => value !== meeting);
                }
            });
        }, Date.now);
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
