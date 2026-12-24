import { builtInThemes, resolveTheme } from '@mlearn/theme';
import type { GalleryFixture } from '../src/fixtures';

const { pills } = resolveTheme(builtInThemes[0]);
const drawing = (tone: keyof typeof pills) => `data:image/svg+xml,${encodeURIComponent(
  `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 80 80"><path d="M0 0h80v80H0Z" fill="${pills[tone].surface}"/><g fill="${pills[tone].text}"><circle cx="40" cy="34" r="16"/><path d="M12 80a28 28 0 0 1 56 0Z"/></g></svg>`)}`;

export default {
  props: { pictures: [null] },
  variants: [
    { name: 'One picture', props: { pictures: [drawing('info')] } },
    { name: 'Two people', props: { pictures: [drawing('info'), drawing('warning')] } },
    { name: 'One of two without a picture', props: { pictures: [drawing('info'), null] } },
    { name: 'Header', props: { pictures: [null, null], size: 32 } },
  ],
} satisfies GalleryFixture;
