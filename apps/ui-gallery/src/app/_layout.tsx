import { Stack } from 'expo-router';
import { UIProvider } from '@mlearn/ui/provider';
import { GallerySettingsProvider, useGallerySettings } from '../GallerySettings';

export default function GalleryLayout() {
  return <GallerySettingsProvider><Screens /></GallerySettingsProvider>;
}

function Screens() {
  const { settings } = useGallerySettings();
  return <UIProvider language={settings.language}><Stack screenOptions={{ headerShown: false }} /></UIProvider>;
}
