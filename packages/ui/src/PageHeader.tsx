import type { ReactNode, Ref } from 'react';
import { Image, View, type ImageSourcePropType, type Text as NativeText } from 'react-native';
import { StyleSheet, useUnistyles } from 'react-native-unistyles';
import { useTexts } from '@mlearn/texts/react';
import type { Said } from '@mlearn/texts';
import type { ResolvedTheme } from '@mlearn/theme';
import { Button } from './Button';
import { Icon, type IconName } from './Icon';
import { useFormFactor } from './primitives/FormFactor';
import { useTouchLayout } from './primitives/PointerLayout';
import { Text } from './primitives/Text';

/** What a screen says about itself. Where it stands and how it lines up is the header's. */
export interface PageHeaderProps {
  readonly title: Said;
  /** Focused by the screen when something closes that stood over it. */
  readonly titleRef?: Ref<NativeText>;
  /** Names the heading for a screen reader where the title is the name of the app. */
  readonly titleLabel?: Said;
  readonly icon?: IconName;
  /** The mark of the app, on its first page. */
  readonly logo?: { readonly source: ImageSourcePropType; readonly label: Said };
  /** How far it is, on the title's own line of writing, such as the items of a session. */
  readonly progress?: Said;
  /** One muted line under the title. */
  readonly note?: Said;
  /** The way back. In touch layouts it is in the screen's capsule. */
  readonly back?: { readonly label: Said; readonly onPress: () => void; readonly disabled?: boolean };
  /** What belongs to the title and stands right beside it, such as the neighbouring places. */
  readonly beside?: ReactNode;
  /** At the end of the title's line. */
  readonly actions?: ReactNode;
  /** Further rows below the title's line. */
  readonly rows?: ReactNode;
}

/** The one page header: everything in the title's line shares its centre, and the note stands under the title alone. */
export function PageHeader({ title, titleRef, titleLabel, icon, logo, progress, note, back, beside, actions, rows }: PageHeaderProps) {
  const read = useTexts();
  const { theme } = useUnistyles();
  const touch = useFormFactor() !== 'desktop';
  const tallButtons = useTouchLayout();
  return <>
    <View>
      <View testID="page-header-line" style={styles.line(!!logo, touch)}>
        <View style={styles.titled(!!icon, progress !== undefined)}>
          {back ? <Button label={back.label} icon="arrowLeft" iconOnly variant="quiet" size="compact" disabled={back.disabled} onPress={back.onPress} /> : null}
          {icon ? <Icon name={icon} size={20} color={theme.colors.text} /> : null}
          {logo ? <Image source={logo.source} style={styles.logo} accessibilityLabel={read(logo.label)} /> : null}
          <View style={styles.title}><Text ref={titleRef} variant={logo ? 'shellTitle' : 'heading'} accessibilityRole="header" accessibilityLabel={titleLabel}
            numberOfLines={progress === undefined ? undefined : 1} {...(titleRef ? { accessible: true, tabIndex: -1 } : {})}>{title}</Text>
            {progress === undefined ? null : <Text variant="caption" muted numberOfLines={1}>{progress}</Text>}</View>
          {beside}
        </View>
        {actions ? <View style={styles.actions(!!logo, touch)}>{actions}</View> : null}
      </View>
      {note ? <View style={styles.note(!!back, !!icon, progress !== undefined, tallButtons)}><Text variant="caption" muted>{note}</Text></View> : null}
    </View>
    {rows}
  </>;
}

/** Between the title and each of the things before it. */
const lead = (theme: ResolvedTheme, icon: boolean, counted: boolean) => icon || counted ? theme.spacing.compact : theme.spacing.small;

const styles = StyleSheet.create(theme => ({
  // The app's own line stays one on a phone: there the choice of the language gives way first.
  line: (front: boolean, touch: boolean) => ({ flexDirection: 'row', flexWrap: front && touch ? 'nowrap' : 'wrap', alignItems: 'center',
    justifyContent: 'space-between', gap: front ? theme.spacing.medium : theme.spacing.compact, maxWidth: '100%' }),
  // Beside how far it is, a long title is cut and never pushed to the next row.
  titled: (icon: boolean, counted: boolean) => ({ flexDirection: 'row', flexWrap: counted ? 'nowrap' : 'wrap', alignItems: 'center', gap: lead(theme, icon, counted),
    minWidth: 0, maxWidth: '100%' }),
  title: { flexDirection: 'row', alignItems: 'baseline', gap: theme.spacing.small, flexShrink: 1, minWidth: 0 },
  logo: { width: 24, height: 24 },
  actions: (front: boolean, touch: boolean) => ({ flexDirection: 'row', alignItems: 'center', minWidth: 0,
    ...(front && touch ? { flex: 1, justifyContent: 'flex-end', gap: theme.spacing.small }
      : { flexWrap: 'wrap', gap: theme.spacing.compact, maxWidth: '100%' }) }),
  // As far in as what stands before the title.
  note: (back: boolean, icon: boolean, counted: boolean, tall: boolean) => ({ paddingTop: theme.spacing.tiny,
    paddingLeft: (back ? theme.controls.height[tall ? 'touch' : 'compact'] + lead(theme, icon, counted) : 0) + (icon ? 20 + lead(theme, icon, counted) : 0) }),
}));
