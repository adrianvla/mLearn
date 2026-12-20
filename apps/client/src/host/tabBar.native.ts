import { Platform } from 'react-native';

// PROBE — DEFAULT — review: iOS draws the platform tab bar; Android navigates from screen headers like web and desktop.
export const nativeTabBar = Platform.OS === 'ios';
