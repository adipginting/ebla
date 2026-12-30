use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;

fn command_available(program: &str) -> bool {
    Command::new(program)
        .arg("--version")
        .output()
        .map(|output| output.status.success())
        .unwrap_or(false)
}

fn run(command: &mut Command) -> String {
    let output = command.output().expect("failed to start command");
    assert!(
        output.status.success(),
        "command failed with status {:?}\nstdout:\n{}\nstderr:\n{}",
        output.status,
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).expect("command output was not UTF-8")
}

fn field(deb: &Path, name: &str) -> String {
    run(Command::new("dpkg-deb")
        .arg("-f")
        .arg(deb)
        .arg(name))
    .trim()
    .to_string()
}

#[test]
fn deb_builder_creates_system_package_with_expected_layout() {
    if !command_available("dpkg-deb") || !command_available("dpkg") {
        eprintln!("skipping Debian package test: dpkg-deb and dpkg are required");
        return;
    }

    let architecture = run(Command::new("dpkg").arg("--print-architecture"))
        .trim()
        .to_string();
    let root = PathBuf::from(std::env::temp_dir()).join(format!(
        "ebla-deb-test-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir_all(&root).unwrap();

    let fake_binary = root.join("fake-ebla");
    fs::write(&fake_binary, "#!/bin/sh\nexit 0\n").unwrap();
    fs::set_permissions(&fake_binary, fs::Permissions::from_mode(0o755)).unwrap();

    let output_dir = root.join("deb output");
    let script = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("scripts/package-deb.sh");
    let output = Command::new("bash")
        .arg(&script)
        .arg("--binary")
        .arg(&fake_binary)
        .arg("--output-dir")
        .arg(&output_dir)
        .arg("--version")
        .arg("9.8.7-1")
        .arg("--maintainer")
        .arg("Ebla Test <test@example.invalid>")
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "package-deb.sh failed:\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );

    let deb = output_dir.join(format!("ebla_9.8.7-1_{architecture}.deb"));
    assert!(deb.is_file(), "expected package at {deb:?}");
    assert_eq!(field(&deb, "Package"), "ebla");
    assert_eq!(field(&deb, "Version"), "9.8.7-1");
    assert_eq!(field(&deb, "Architecture"), architecture);
    assert_eq!(
        field(&deb, "Maintainer"),
        "Ebla Test <test@example.invalid>"
    );
    let installed_size = field(&deb, "Installed-Size");
    assert!(
        installed_size.parse::<u64>().is_ok(),
        "Installed-Size should be numeric, got {installed_size}"
    );
    let depends = field(&deb, "Depends");
    let dependency_names: Vec<&str> = depends
        .split(',')
        .filter_map(|dependency| dependency.trim().split_whitespace().next())
        .collect();
    for expected in [
        "libc6",
        "libegl1",
        "libfontconfig1",
        "libgcc-s1",
        "libgles2",
        "libvulkan1",
        "libwayland-client0",
        "libwayland-egl1",
        "libxcb1",
        "libxkbcommon-x11-0",
        "libxkbcommon0",
    ] {
        assert!(
            dependency_names.contains(&expected),
            "Depends is missing {expected}: {depends}"
        );
    }

    let contents = run(Command::new("dpkg-deb").arg("--contents").arg(&deb));
    let mut required_files: Vec<String> = [
        "./usr/bin/ebla",
        "./usr/share/applications/ebla.desktop",
        "./usr/share/icons/hicolor/scalable/apps/ebla.svg",
        "./usr/share/doc/ebla/copyright",
        "./usr/share/doc/ebla/LICENSE",
        "./usr/share/doc/ebla/OFL-1.1.txt",
    ]
    .into_iter()
    .map(str::to_string)
    .collect();
    for size in [32, 48, 64, 128, 256, 512] {
        required_files.push(format!(
            "./usr/share/icons/hicolor/{size}x{size}/apps/ebla.png"
        ));
    }
    for required in required_files {
        assert!(
            contents.lines().any(|line| line.ends_with(&required)),
            "package is missing {required}:\n{contents}"
        );
    }
    assert!(
        contents.lines().all(|line| line.contains("root/root")),
        "package files should be root-owned:\n{contents}"
    );
    let binary_line = contents
        .lines()
        .find(|line| line.ends_with("./usr/bin/ebla"))
        .expect("binary entry");
    assert!(
        binary_line.starts_with("-rwxr-xr-x"),
        "binary should be executable: {binary_line}"
    );

    let extracted = root.join("extracted");
    run(Command::new("dpkg-deb")
        .arg("-x")
        .arg(&deb)
        .arg(&extracted));
    let desktop =
        fs::read_to_string(extracted.join("usr/share/applications/ebla.desktop")).unwrap();
    assert!(desktop.contains("Exec=ebla %F"));
    assert!(desktop.contains("Icon=ebla"));
    assert!(desktop.contains("MimeType=text/markdown;text/x-markdown;application/epub+zip;"));

    let copyright =
        fs::read_to_string(extracted.join("usr/share/doc/ebla/copyright")).unwrap();
    assert!(copyright.contains("License: GPL-2.0-only"), "{copyright}");
    assert!(
        copyright.contains("Third-party crates") && copyright.contains("own licenses"),
        "copyright should scope GPL to ebla's own work: {copyright}"
    );
    let license =
        fs::read_to_string(extracted.join("usr/share/doc/ebla/LICENSE")).unwrap();
    assert!(
        license.contains("GNU GENERAL PUBLIC LICENSE") && license.contains("Version 2"),
        "installed LICENSE should be the GPL-2 text"
    );

    let control_dir = root.join("control");
    run(Command::new("dpkg-deb")
        .arg("-e")
        .arg(&deb)
        .arg(&control_dir));
    for script in ["postinst", "postrm"] {
        let path = control_dir.join(script);
        assert!(path.is_file(), "missing maintainer script: {script}");
        let mode = fs::metadata(&path).unwrap().permissions().mode();
        assert!(mode & 0o111 != 0, "{script} should be executable");
    }

    let _ = fs::remove_dir_all(&root);
}
