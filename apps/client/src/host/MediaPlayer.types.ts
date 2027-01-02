import type { ReactNode } from 'react';
import type { Phrase } from '@mlearn/texts';
export type PlaybackState={playing:boolean;positionMs:number};
export type MediaController={subtitleBottomInset:number;seekTo:(positionMs:number)=>void;pauseAndRead:()=>{positionMs:number;durationMs:number};
  /** Applies shared playback without reporting it as the learner's own; false when the platform refused to start playback. */
  follow:(state:PlaybackState)=>Promise<boolean>};
export type MediaPlayerProps={uri:string;initialPositionMs:number;playbackRate?:number;controls?:ReactNode;
  /** The picture stands in the middle of the free height instead of at its top. */
  centred?:boolean;
  /** Touch web: the screen's way back, leading the capsule its controls become. */
  leading?:ReactNode;audioTrack?:number|null;onAudioTracks?:(count:number)=>void;
  /** Whether it plays with its sound on. A phone's own volume is not known here, so a silent phone counts as heard. */
  onAudible?:(audible:boolean)=>void;onController:(controller:MediaController)=>void;onProgress:(positionMs:number,durationMs:number,checkpoint:boolean)=>void;
  /** The learner's own play, pause or seek through the player's controls. */
  onUserPlayback?:(state:PlaybackState)=>void;onError:(message:Phrase,detail?:string)=>void};
