use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::process::Command;

#[test]
fn user_installer_installs_launcher_and_icons() {
    let root = PathBuf::from(std::env::temp_dir()).join(format!(
        "ebla-install-test-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let home = root.join("home with space");
    let data_home = home.join(".local/share");
    fs::create_dir_all(&root).unwrap();
    fs::create_dir_all(&data_home).unwrap();
    let fake_binary = root.join("fake-ebla");
    fs::write(&fake_binary, "#!/bin/sh\nexit 0\n").unwrap();
    fs::set_permissions(&fake_binary, fs::Permissions::from_mode(0o755)).unwrap();

    let script = format!("{}/scripts/install-user.sh", env!("CARGO_MANIFEST_DIR"));
    let output = Command::new("bash")
        .arg(&script)
        .env("HOME", &home)
        .env("XDG_DATA_HOME", &data_home)
        .env("EBLA_BIN", &fake_binary)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "installer failed:\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );

    let installed_bin = home.join(".local/bin/ebla");
    assert!(installed_bin.is_file());
    assert_ne!(fs::metadata(&installed_bin).unwrap().permissions().mode() & 0o111, 0);

    let desktop_path = data_home.join("applications/ebla.desktop");
    let desktop = fs::read_to_string(&desktop_path).unwrap();
    assert!(
        desktop.contains(&format!(
            "Exec=\"{}\" %F",
            installed_bin.to_string_lossy()
        )),
        "installed desktop entry did not quote the absolute Exec path:\n{desktop}"
    );
    assert!(desktop.contains("Icon=ebla"));
    assert!(desktop.contains("MimeType=text/markdown;text/x-markdown;application/epub+zip;"));

    let hicolor = data_home.join("icons/hicolor");
    assert!(hicolor.join("scalable/apps/ebla.svg").is_file());
    for size in [32, 48, 64, 128, 256, 512] {
        let icon = hicolor.join(format!("{size}x{size}/apps/ebla.png"));
        assert!(icon.is_file(), "missing icon {icon:?}");
    }

    let _ = fs::remove_dir_all(&root);
}
