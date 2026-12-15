const path = require('node:path');
// Same Unistyles processing as the product client, so components render identically.
module.exports = function (api) {
  api.cache(true);
  return {
    presets: ['babel-preset-expo'],
    plugins: [['react-native-unistyles/plugin', {
      root: path.resolve(__dirname, '../../packages/ui/src'),
      autoProcessPaths: ['packages/ui/src', 'apps/ui-gallery/src', 'apps/ui-gallery/fixtures'],
      autoProcessImports: ['@mlearn/theme', '@mlearn/theme/runtime'],
    }]],
  };
};
