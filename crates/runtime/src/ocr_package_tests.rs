use crate::{
    BundledPackage, Runtime, RuntimeExecutor, catalog::Manifest,
    native_test_profile::NativeTestProfile,
};
use mlearn_language_host::CodePolicy;
use std::path::Path;

fn bundled(id: &str) -> BundledPackage {
    let artifacts = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/plugin-cdn");
    let read = |path: &str| std::fs::read(artifacts.join(path)).unwrap();
    let manifests: Vec<Manifest> = serde_json::from_slice(&read("bundle.json")).unwrap();
    let mut manifests = manifests.into_iter();
    let manifest = manifests.find(|manifest| manifest.id == id).unwrap();
    let assets = manifest.assets.iter();
    BundledPackage {
        code: read(&manifest.code.path),
        assets: assets
            .map(|(key, artifact)| (key.clone(), read(&artifact.path).into()))
            .collect(),
        manifest,
    }
}

#[test]
fn a_recogniser_that_was_read_once_is_told_while_a_word_is_looked_up() {
    let profile = NativeTestProfile::new();
    let runtime = Runtime::open(
        profile.path(),
        CodePolicy::MobileBundled,
        None,
        vec![bundled("org.mlearn.english")],
    )
    .unwrap();
    let executor = RuntimeExecutor::new(runtime);
    let read = executor.ocr_package_profiles().unwrap();
    assert_eq!(read[0].package_id, "org.mlearn.english");

    let _looking_up = executor.guest.lock().unwrap_or_else(|error| panic!("{error}"));
    let kept = executor.ocr_package_profiles().unwrap();
    assert_eq!(kept[0].profile, read[0].profile);
}
