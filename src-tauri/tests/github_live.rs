//! Test de bout en bout contre la vraie organisation GitHub (réseau requis).
//! Lancer avec : `cargo test --test github_live -- --ignored`
//! Windows uniquement : il vérifie l'asset Windows de la release de Koe.
#![cfg(windows)]

use futures_util::StreamExt;
use kotoba_launcher_lib::github::{select_asset, GitHub};
use kotoba_launcher_lib::installer::extract_vst3_bundles;

#[tokio::test]
#[ignore = "réseau : interroge api.github.com"]
async fn koe_release_downloads_and_extracts() {
    let gh = GitHub::new().unwrap();

    let repos = gh.org_repos().await.unwrap();
    assert!(repos.iter().any(|r| r.name == "Koe"), "Koe absent de l'organisation");
    assert!(repos.iter().any(|r| r.is_launcher()), "le dépôt du launcher doit être reconnu");

    let release = gh.latest_release("Koe").await.unwrap().expect("Koe doit avoir une release publiée");
    let asset = select_asset(&release.assets).expect("asset Windows introuvable");
    assert!(asset.name.to_lowercase().contains("windows"), "asset choisi : {}", asset.name);

    let dir = std::env::temp_dir().join(format!("kotoba-live-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let zip_path = dir.join(&asset.name);
    let resp = gh.http().get(&asset.download_url).send().await.unwrap().error_for_status().unwrap();
    let mut bytes = Vec::new();
    let mut stream = resp.bytes_stream();
    while let Some(chunk) = stream.next().await {
        bytes.extend_from_slice(&chunk.unwrap());
    }
    assert_eq!(bytes.len() as u64, asset.size);
    std::fs::write(&zip_path, &bytes).unwrap();

    let bundles = extract_vst3_bundles(&zip_path, &dir.join("out")).unwrap();
    assert_eq!(bundles, vec!["Koe.vst3".to_string()]);
    assert!(dir.join("out/Koe.vst3/Contents/x86_64-win/Koe.vst3").is_file());
    std::fs::remove_dir_all(&dir).unwrap();
}
