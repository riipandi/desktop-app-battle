//! Writes a throwaway minisign keypair, a fake update artifact, and update manifests in the
//! `cargo-packager-updater` format. Everything lands in one directory (default
//! `results/tmp/http/update`), which the fixture server serves next to `items.json`.
//!
//! Usage: update-fixtures <out-dir> <base-url> <target>
//!   base-url  where the directory is served, e.g. http://127.0.0.1:8788/update
//!   target    updater platform key, e.g. macos-aarch64

use std::fs;
use std::io::Cursor;
use std::path::PathBuf;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use minisign::KeyPair;
use serde_json::json;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [out, base, target] = args.as_slice() else {
        eprintln!("usage: update-fixtures <out-dir> <base-url> <target>");
        std::process::exit(2);
    };
    let out = PathBuf::from(out);
    fs::create_dir_all(&out).expect("create the output directory");

    let KeyPair { pk, sk } = KeyPair::generate_unencrypted_keypair().expect("generate a keypair");
    let artifact: Vec<u8> = (0..8192u32).map(|i| (i * 31 % 251) as u8).collect();
    let signature = minisign::sign(
        Some(&pk),
        &sk,
        Cursor::new(&artifact),
        Some("fixture artifact"),
        Some("signature from update-fixtures"),
    )
    .expect("sign the artifact");
    let signature_text = signature.to_string();
    let signature_b64 = STANDARD.encode(&signature_text);
    // The updater wants the whole `.pub` file content, base64 encoded.
    let pubkey_b64 = STANDARD.encode(pk.to_box().expect("public key box").to_string());

    fs::write(out.join("app.tar.gz"), &artifact).unwrap();
    fs::write(out.join("app.tar.gz.sig"), &signature_text).unwrap();
    fs::write(out.join("pubkey.b64"), &pubkey_b64).unwrap();

    let manifest = |version: &str, signature: &str| {
        json!({
            "version": version,
            "notes": "Fixture release",
            "pub_date": "2026-12-04T12:00:00Z",
            "platforms": {
                target.as_str(): {
                    "format": "app",
                    "signature": signature,
                    "url": format!("{base}/app.tar.gz"),
                }
            }
        })
        .to_string()
    };
    // A newer version than the bench apps (0.1.0): "update available".
    fs::write(out.join("latest.json"), manifest("0.2.0", &signature_b64)).unwrap();
    // The same version as the bench apps: "up to date".
    fs::write(out.join("current.json"), manifest("0.1.0", &signature_b64)).unwrap();
    // A newer version whose signature belongs to other bytes: verification must fail.
    let other = minisign::sign(
        Some(&pk),
        &sk,
        Cursor::new(b"other bytes".as_slice()),
        None,
        None,
    )
    .expect("sign other bytes");
    let other_b64 = STANDARD.encode(other.to_string());
    fs::write(out.join("tampered.json"), manifest("0.2.0", &other_b64)).unwrap();
    println!("wrote {}", out.display());
    println!("pubkey={pubkey_b64}");
}
