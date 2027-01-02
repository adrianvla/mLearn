const { withGradleProperties, withProjectBuildGradle } = require('expo/config-plugins');
const { mergeContents } = require('@expo/config-plugins/build/utils/generateCode');

// What the phone says when it asks for a permission, in each language that has it.
const catalogues = {
  en: require('../../packages/texts/catalogue/en.json'), de: require('../../packages/texts/catalogue/de.json'), fr: require('../../packages/texts/catalogue/fr.json'),
  ja: require('../../packages/texts/catalogue/ja.json'), ru: require('../../packages/texts/catalogue/ru.json'),
};
const permissions = Object.entries(catalogues).flatMap(([language, { 'permission.localNetwork': entry }]) =>
  entry ? [[language, { NSLocalNetworkUsageDescription: entry.text }]] : []);

// The Rust bridge ships these two ABIs. Do not produce APKs that advertise
// 32-bit runtimes without the corresponding native library.
module.exports = ({ config }) => {
  const [[, english], ...translated] = permissions;
  config = { ...config, ios: { ...config.ios, infoPlist: { ...config.ios?.infoPlist, ...english } },
    locales: Object.fromEntries(translated.map(([language, ios]) => [language, { ios }])) };
  config = withGradleProperties(config, (mod) => {
    mod.modResults = mod.modResults.filter((entry) => entry.key !== 'reactNativeArchitectures');
    mod.modResults.push({
      type: 'property',
      key: 'reactNativeArchitectures',
      value: 'arm64-v8a,x86_64',
    });
    return mod;
  });
  return withProjectBuildGradle(config, (mod) => {
    if (mod.modResults.language !== 'groovy') throw new Error('The Android toolchain mod requires a Groovy project');
    mod.modResults.contents = mergeContents({
      tag: 'mlearn-android-ndk',
      src: mod.modResults.contents,
      anchor: /apply plugin:\s*["']expo-root-project["']/,
      offset: 0,
      comment: '//',
      // Cargo inherits ANDROID_NDK_HOME. Configure both Expo's root default
      // and libraries such as Unistyles that otherwise use AGP's separate NDK.
      newSrc: `def mlearnNdkHome = System.getenv('ANDROID_NDK_HOME')
if (mlearnNdkHome) {
  def ndkProperties = new Properties()
  new File(mlearnNdkHome, 'source.properties').withInputStream { ndkProperties.load(it) }
  def selectedVersion = ndkProperties.getProperty('Pkg.Revision')?.trim()
  if (!selectedVersion) throw new GradleException('Selected Android NDK lacks Pkg.Revision')
  rootProject.ext.ndkVersion = selectedVersion
}
subprojects { subproject ->
  ['com.android.application', 'com.android.library'].each { packageId ->
    subproject.plugins.withId(packageId) {
      subproject.extensions.getByName('android').ndkVersion = rootProject.ext.ndkVersion
    }
  }
}
`,
    }).contents;
    return mod;
  });
};
