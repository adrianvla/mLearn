export type ExternalCaptureKind = 'clipboard' | 'screen';
type CaptureFailure = 'permission_denied' | 'cancelled' | 'empty' | 'too_large' | 'busy' | 'unavailable' | 'failed';
type CaptureOutcome = { readonly state: 'captured'; readonly sourceId: string }
  | { readonly state: CaptureFailure };

export type ExternalCaptureHost = {
  readonly screen: boolean;
  /** `name` is what the source will be called, already worded. */
  capture(kind: ExternalCaptureKind, packageId: string, name: string): Promise<CaptureOutcome>;
  subscribeLookup(open: () => void): Promise<() => void>;
};

export function parseExternalCapture(value: unknown): CaptureOutcome {
  if (!value || typeof value !== 'object' || !('state' in value)) return { state: 'failed' };
  switch (value.state) {
    case 'captured':
      return 'sourceId' in value && typeof value.sourceId === 'string'
        && /^document-[a-f0-9]{64}$/.test(value.sourceId)
        ? { state: 'captured', sourceId: value.sourceId } : { state: 'failed' };
    case 'permission_denied':
    case 'cancelled':
    case 'empty':
    case 'too_large':
    case 'busy':
    case 'unavailable':
    case 'failed':
      return { state: value.state };
    default:
      return { state: 'failed' };
  }
}
