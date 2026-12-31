import type { Page } from '@playwright/test';

/**
 * The microphone is host hardware. macOS headless Chromium never settles getUserMedia without the
 * OS microphone permission, so journeys substitute only the capture device: a generated voice-like
 * signal (one second on after `quiet` seconds, repeating) or the OS denial error. The app's own
 * voice detection, recording, transcription, reply, playback and interruption code still runs.
 */
export async function useGeneratedMicrophone(page: Page, quiet = 0.3) {
  await page.addInitScript(quiet => {
    navigator.mediaDevices.getUserMedia = async () => {
      const context = new AudioContext();
      await context.resume();
      const tone = context.createOscillator();
      const gain = context.createGain();
      const output = context.createMediaStreamDestination();
      tone.connect(gain); gain.connect(output);
      gain.gain.setValueAtTime(0, context.currentTime);
      for (let at = 0; at < 600; at += quiet + 2.7) {
        gain.gain.setValueAtTime(0.6, context.currentTime + at + quiet);
        gain.gain.setValueAtTime(0, context.currentTime + at + quiet + 1);
      }
      tone.start();
      return output.stream;
    };
  }, quiet);
}

export async function denyMicrophone(page: Page) {
  await page.addInitScript(() => {
    navigator.mediaDevices.getUserMedia = async () => { throw new DOMException('Permission denied', 'NotAllowedError'); };
  });
}
