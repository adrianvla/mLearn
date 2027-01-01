import { View } from 'react-native';
import { StyleSheet } from 'react-native-unistyles';
import type { SurfaceRole } from '@mlearn/theme';
import { Badge } from '@mlearn/ui/badge';
import { Button, type ButtonProps } from '@mlearn/ui/button';
import { FailureNotice } from '@mlearn/ui/failure-notice';
import { Surface } from '@mlearn/ui/ground';
import { Facts } from '@mlearn/ui/layout';
import { Menu } from '@mlearn/ui/menu';
import { SegmentedControl } from '@mlearn/ui/segmented-control';
import { Select } from '@mlearn/ui/select';
import { Switch } from '@mlearn/ui/switch';
import { Text } from '@mlearn/ui/text';
import { TextField } from '@mlearn/ui/text-field';

const noop = () => {};
const roles: readonly SurfaceRole[] = ['page', 'pane', 'bar', 'tile', 'raised', 'message', 'stage', 'overlay', 'popover', 'translation'];
const variants: readonly NonNullable<ButtonProps['variant']>[] = ['primary', 'secondary', 'quiet', 'disclosure', 'option'];
const choices = [{ value: 'one', label: 'One' }, { value: 'two', label: 'Two' }];

/** Every control on every ground. None of them is told what it stands on. Glass has the fill it has over a page. */
export function Grounds() {
  return <View style={styles.section} testID="gallery-grounds">
    <Text variant="groupTitle" accessibilityRole="header">Controls on each surface</Text>
    <View style={styles.grid}>{roles.map(role => <Surface key={role} role={role} {...(role === 'overlay' ? { look: { fill: 'dense' as const } } : {})} style={styles.ground} testID={`ground:${role}`}>
      <Text variant="listTitle">{role}</Text>
      <Text variant="caption" muted>Muted text</Text>
      <View style={styles.row}>{variants.map(variant => <Button key={variant} label={variant} variant={variant} size="compact" onPress={noop} />)}</View>
      <View style={styles.row}>
        <Button label="Known" variant="pill" tone="positive" size="compact" onPress={noop} />
        <Button label="Copy" icon="copy" iconOnly variant="quiet" size="compact" onPress={noop} />
        <Menu label="More" icon="more" actions={[{ id: 'one', label: 'One', onPress: noop }]} />
        <Badge label="Badge" variant="label" size="compact" /><Badge label="Known" state="positive" variant="label" size="compact" />
        <Switch label="Setting" value={false} onValueChange={noop} />
      </View>
      <View style={styles.row}><Select label="Choice" size="compact" value="one" options={choices} onValueChange={noop} />
        <SegmentedControl value="one" options={choices} onValueChange={noop} /></View>
      <TextField label="Field" variant="composer" placeholder="Write here" value="" onChangeText={noop} />
      <FailureNotice message="This wasn’t saved."><Button label="Retry" variant="secondary" size="compact" onPress={noop} /></FailureNotice>
      <Facts facts={[{ label: 'Level', value: 'A2' }]} />
    </Surface>)}</View>
  </View>;
}

const styles = StyleSheet.create(theme => ({
  section: { gap: theme.spacing.small, paddingVertical: theme.spacing.medium },
  grid: { flexDirection: 'row', flexWrap: 'wrap', gap: theme.spacing.compact },
  ground: { width: 360, maxWidth: '100%', padding: theme.spacing.compact, gap: theme.spacing.small },
  row: { flexDirection: 'row', flexWrap: 'wrap', alignItems: 'center', gap: theme.spacing.small },
}));
