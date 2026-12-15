const { getDefaultConfig } = require('expo/metro-config');
const path = require('node:path');
const config = getDefaultConfig(__dirname);
// Theme documents live outside the workspaces; watch them so edits refresh.
config.watchFolders.push(path.resolve(__dirname, '../../resources'));
module.exports = config;
