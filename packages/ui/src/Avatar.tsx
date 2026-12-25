import { Image, View } from 'react-native';
import { StyleSheet, useUnistyles } from 'react-native-unistyles';
import type {} from '@mlearn/theme/runtime';
import { Icon } from './Icon';
import { surface } from './primitives/Surface';

/** The people of a row or header in one circle: one picture, or two split down the middle. The name beside it says who. */
export function Avatar({ pictures, size = 44 }: {
  /** One entry for each person; null where that person has no picture. */
  readonly pictures: readonly (string | null)[];
  readonly size?: number;
}) {
  const { theme } = useUnistyles();
  // Read on every render, with pictures too: the hook follows a changed theme only once a value was read from it.
  const neutral = theme.colors.muted;
  const shown = pictures.some(Boolean) ? pictures.slice(0, 2) : [null];
  return <View testID="avatar" aria-hidden style={styles.circle(size)}>
    {shown.map((picture, index) => <View key={index} style={styles.part}>
      {picture ? <Image source={{ uri: picture }} resizeMode="cover" style={styles.picture} />
        : <Icon name="people" size={size / (shown.length + 1)} color={neutral} />}
    </View>)}
  </View>;
}

const styles = StyleSheet.create(theme => ({
  circle: (size: number) => ({ width: size, height: size, flexShrink: 0, flexDirection: 'row', gap: 2, overflow: 'hidden',
    ...surface(theme, 'control', { capsule: true, outline: false, flat: true }) }),
  part: { flex: 1, minWidth: 0, alignItems: 'center', justifyContent: 'center' },
  picture: { width: '100%', height: '100%' },
}));
