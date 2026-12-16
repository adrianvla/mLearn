import { Stack } from 'expo-router';
import { UIProvider } from '@mlearn/ui/provider';
import { GallerySettingsProvider } from '../GallerySettings';

export default function GalleryLayout() {
  return <UIProvider><GallerySettingsProvider>
    <Stack screenOptions={{ headerShown: false }} />
  </GallerySettingsProvider></UIProvider>;
}
