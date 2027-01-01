import { useRef, useState, type ReactNode } from 'react';
import { View, type Text as NativeText } from 'react-native';
import { StyleSheet } from 'react-native-unistyles';
import { text, type Said } from '@mlearn/texts';
import { Button } from './Button';
import { GroundContext, useGround } from './primitives/Ground';
import { Text } from './primitives/Text';
import { useKeptFromHints } from './primitives/Tooltip';

export interface FailureNoticeProps {
  /** One plain sentence naming what did not happen. */
  readonly message: Said;
  /** Raw platform/runtime text, shown only behind the Details disclosure. */
  readonly detail?: Said | null;
  readonly tone?: 'content' | 'media';
  /** `row`: inside a row, no larger than the row's own title. `bar`: in a toolbar, on one line with its recovery. */
  readonly size?: 'default' | 'row' | 'bar';
  /** The one recovery action beside the message. */
  readonly children?: ReactNode;
  readonly testID?: string;
}

export function FailureNotice({ message, detail, tone: asked, size = 'default', children, testID }: FailureNoticeProps) {
  const ground = useGround();
  const tone = asked ?? ground;
  const [open, setOpen] = useState(false);
  const sentence = useRef<NativeText>(null);
  const recovery = useRef<View>(null);
  useKeptFromHints(sentence, 'sentence');
  useKeptFromHints(recovery, 'always');
  return <GroundContext.Provider value={tone}><View style={[styles.root, size === 'bar' && styles.bar]} testID={testID}>
    <Text ref={sentence} tone={tone} variant={size === 'default' ? undefined : 'caption'} accessibilityRole="alert">{message}</Text>
    {children || detail ? <View ref={recovery} style={styles.actions}>
      {children}
      {detail ? <Button label={text('failure.details')} variant="disclosure" size="compact" iconPosition="leading"
        icon={open ? 'chevronDown' : 'chevronRight'} accessibilityState={{ expanded: open }}
        onPress={() => setOpen(value => !value)} /> : null}
    </View> : null}
    {open && detail ? <Text tone={tone} variant="detail" muted selectable>{detail}</Text> : null}
  </View></GroundContext.Provider>;
}

const styles = StyleSheet.create(theme => ({
  root: { gap: theme.spacing.compact, minWidth: 0 },
  bar: { flexDirection: 'row', flexWrap: 'wrap', alignItems: 'center', flexShrink: 1 },
  // As wide as its buttons: what lies beside them is free for a hint.
  actions: { alignSelf: 'flex-start', maxWidth: '100%', flexDirection: 'row', flexWrap: 'wrap', alignItems: 'center', gap: theme.spacing.small },
}));
