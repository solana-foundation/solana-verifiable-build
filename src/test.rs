mod tests {
    use anyhow::Context;
    use regex::Regex;
    use std::io::Write;
    use std::process::Stdio;

    fn test_verify_program_hash_helper(expected_hash: &str, args: &[&str]) -> anyhow::Result<()> {
        // If the target/debug/solana-verify file does not exist, return a clear error
        let binary_path = "./target/debug/solana-verify";
        if !std::path::Path::new(binary_path).exists() {
            anyhow::bail!(
                "Binary not found at {binary_path}\n\
                 Please build it first by running: cargo build"
            );
        }

        let mut child = std::process::Command::new(binary_path)
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .context("Failed to execute solana-verify command")?;

        if let Some(mut stdin) = child.stdin.take() {
            stdin.write_all(b"n")?;
        }

        let output = child
            .wait_with_output()
            .context("Failed to wait for solana-verify command")?;

        if !output.status.success() {
            let error = String::from_utf8_lossy(&output.stderr);
            anyhow::bail!("Command failed: {}", error);
        }

        // Print the last 10 lines of the output
        let output_str = String::from_utf8_lossy(&output.stdout);
        let lines: Vec<&str> = output_str.split('\n').collect();
        let last_10_lines: Vec<String> =
            lines.iter().rev().take(10).map(|s| s.to_string()).collect();
        println!("Last 10 lines of output:\n{}", last_10_lines.join("\n"));

        let re = Regex::new(r"Executable Program Hash from repo: ([a-f0-9]{64})")
            .context("Failed to compile regex")?;

        let program_hash = re
            .captures(&output_str)
            .context("Could not find program hash in output")?
            .get(1)
            .context("Invalid capture group")?
            .as_str();

        assert_eq!(
            program_hash, expected_hash,
            "Program hash {program_hash} does not match expected value {expected_hash}"
        );

        Ok(())
    }

    fn test_local_build_hash_helper(
        build_path: &str,
        executable_path: &str,
        expected_hash: &str,
    ) -> anyhow::Result<()> {
        test_local_build_hash_helper_with_args(
            &["build", build_path],
            executable_path,
            expected_hash,
        )
    }

    fn test_local_build_hash_helper_with_args(
        build_args: &[&str],
        executable_path: &str,
        expected_hash: &str,
    ) -> anyhow::Result<()> {
        let child = std::process::Command::new("./target/debug/solana-verify")
            .args(build_args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .context("Failed to execute solana-verify build command")?;

        let output = child
            .wait_with_output()
            .context("Failed to wait for solana-verify build command")?;

        if !output.status.success() {
            let error = String::from_utf8_lossy(&output.stderr);
            anyhow::bail!("Command failed: {}", error);
        }

        let hash_args = ["get-executable-hash", executable_path];
        let child = std::process::Command::new("./target/debug/solana-verify")
            .args(hash_args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .context("Failed to execute solana-verify get-executable-hash command")?;

        let output = child
            .wait_with_output()
            .context("Failed to wait for solana-verify get-executable-hash command")?;

        if !output.status.success() {
            let error = String::from_utf8_lossy(&output.stderr).trim().to_string();
            anyhow::bail!("Command failed: {}", error);
        }

        let hash = String::from_utf8_lossy(&output.stdout).trim().to_string();
        assert_eq!(
            hash, expected_hash,
            "Program hash {} does not match expected value {}",
            hash, expected_hash
        );

        Ok(())
    }

    #[test]
    fn test_phoenix_v1() -> anyhow::Result<()> {
        const EXPECTED_HASH: &str =
            "6877a5b732b3494b828a324ec846d526d962223959534dbaf4209e0da3b2d6a9";
        let args: Vec<&str> =  "verify-from-repo -um --program-id PhoeNiXZ8ByJGLkxNfZRnkUfjvmuYqLR89jjFHGqdXY https://github.com/Ellipsis-Labs/phoenix-v1 --base-image solanafoundation/solana-verifiable-build@sha256:9b16f14b5d1a8004a036d1b3ac5abc0431d6f8239937d247ccb5569919d89ade".split(" ").collect();
        test_verify_program_hash_helper(EXPECTED_HASH, &args)?;
        Ok(())
    }

    #[test]
    fn test_squads_v3() -> anyhow::Result<()> {
        const EXPECTED_HASH: &str =
            "72da599d9ee14b2a03a23ccfa6f06d53eea4a00825ad2191929cbd78fb69205c";
        let args: Vec<&str> = "verify-from-repo https://github.com/Squads-Protocol/squads-mpl --commit-hash c95b7673d616c377a349ca424261872dfcf8b19d --program-id SMPLecH534NA9acpos4G6x7uf3LWbCAwZQE9e8ZekMu -um --library-name squads_mpl --bpf".split(" ").collect();
        test_verify_program_hash_helper(EXPECTED_HASH, &args)?;
        Ok(())
    }

    #[test]
    fn test_drift_v2() -> anyhow::Result<()> {
        const EXPECTED_HASH: &str =
            "febe4feb7310395adcda7166e92d41a13a383567457a6068613964b72353fa4e";
        let args: Vec<&str> = "verify-from-repo -um --program-id dRiftyHA39MWEi3m9aunc5MzRF1JYuBsbn6VPcn33UH https://github.com/drift-labs/protocol-v2 --commit-hash 0d35029d780b5faf8b80fce84053e862802badc1 --library-name drift --base-image solanafoundation/solana-verifiable-build@sha256:43206149a565ec35da95b1a909f4714f5d5f0d8241c31df24189e517acd18467".split(" ").collect();
        test_verify_program_hash_helper(EXPECTED_HASH, &args)?;
        Ok(())
    }

    #[test]
    fn test_marginfi_v2() -> anyhow::Result<()> {
        const EXPECTED_HASH: &str =
            "890d68f48f96991016222b1fcbc2cc81b8ef2dcbf280c44fe378c523c108fad5";
        let args: Vec<&str> = "verify-from-repo -um --program-id MFv2hWf31Z9kbCa1snEPYctwafyhdvnV7FZnsebVacA https://github.com/mrgnlabs/marginfi-v2 --commit-hash d33e649e415c354cc2a1e3c49131725552d69ba0 --library-name marginfi --base-image solanafoundation/solana-verifiable-build@sha256:78df045659a84dfb1ba481ef69e6d89b0573a2d43c15cde5f371e320450cf334".split(" ").collect();
        test_verify_program_hash_helper(EXPECTED_HASH, &args)?;
        Ok(())
    }

    #[test]
    fn test_games_preset() -> anyhow::Result<()> {
        const EXPECTED_HASH: &str =
            "668ff275819d9276362c6a2636d2a392afe224296e815481b94474785f490025";
        let args: Vec<&str> = "verify-from-repo -um --program-id MkabCfyUD6rBTaYHpgKBBpBo5qzWA2pK2hrGGKMurJt https://github.com/solana-developers/solana-game-preset --commit-hash eaf772fd1f21fe03a9974587f5680635e970be38 --mount-path program --base-image solanafoundation/solana-verifiable-build@sha256:4e6d3e75b2dc4d37c1278b2b6869265208e775e1397d5dc4b7bd4fc2c8dbd76f".split(" ").collect();
        test_verify_program_hash_helper(EXPECTED_HASH, &args)?;
        Ok(())
    }

    #[test]
    fn test_agave_2_1() -> anyhow::Result<()> {
        const EXPECTED_HASH: &str =
            "29e7713aa3c48e242e2847bc031fe2a03eb61aae5ecaec8728131e16934de465";
        let args: Vec<&str> = "verify-from-repo https://github.com/Woody4618/verify-2-1 --program-id kGYz2q2WUYCXhKpgUF4AMR3seDA9eg8sbirP5dhbyhy --commit-hash e0f138fb58b669791c823f44f878cb3547a92a26 --base-image solanafoundation/solana-verifiable-build@sha256:1e077a20f6d52a751e22470f3950a0fbae022f4db92f456bb69c6e0b1499b8a3".split(" ").collect();
        test_verify_program_hash_helper(EXPECTED_HASH, &args)?;
        Ok(())
    }

    #[test]
    fn test_local_example() -> anyhow::Result<()> {
        const EXPECTED_HASH: &str =
            "08d91368d349c2b56c712422f6d274a1e8f1946ff2ecd1dc3efc3ebace52a760";
        test_local_build_hash_helper(
            "./examples/hello_world",
            "./examples/hello_world/target/deploy/hello_world.so",
            EXPECTED_HASH,
        )
    }

    #[test]
    fn test_local_pinocchio_example() -> anyhow::Result<()> {
        const EXPECTED_HASH: &str =
            "8d2e821c04f8c3826abd81b79035e38fc1284862023a18e608086674e2938512";
        test_local_build_hash_helper(
            "./examples/hello_world_pinocchio",
            "./examples/hello_world_pinocchio/target/deploy/hello_world.so",
            EXPECTED_HASH,
        )
    }

    #[test]
    fn test_local_anchor_example() -> anyhow::Result<()> {
        const EXPECTED_HASH: &str =
            "ec383d8f2c815a4855521f442af9470a2ab5a8e0fa61a36bd1463aa5a7e93134";
        test_local_build_hash_helper(
            "./examples/hello_world_anchor",
            "./examples/hello_world_anchor/target/deploy/hello_world.so",
            EXPECTED_HASH,
        )
    }

    #[test]
    fn test_local_pinocchio_example_with_cargo_build_sbf_args() -> anyhow::Result<()> {
        // This test ensures that the --cargo-build-sbf-args flag is correctly passed to
        // the build command and it does affect the resulting hash.
        //
        // The first build uses platform-tools v1.47 while the second build uses
        // platform-tools v1.54, which should produce different hashes for the same source
        // code.

        const EXPECTED_HASH_1_47: &str =
            "1df485441105f79ad2d2e795da85be191aa4abc02148c196fb3334b456266a6c";
        test_local_build_hash_helper_with_args(
            &[
                "build",
                "--cargo-build-sbf-args=--tools-version v1.47",
                "./examples/hello_world_pinocchio",
                "--",
                "--target-dir",
                "target/v1.47",
            ],
            "./examples/hello_world_pinocchio/target/v1.47/deploy/hello_world.so",
            EXPECTED_HASH_1_47,
        )?;

        const EXPECTED_HASH_1_54: &str =
            "c0b2e69079b0c3e04caae20a4e771fa16031bdf7258a26688e1d3b65a1ac8167";
        test_local_build_hash_helper_with_args(
            &[
                "build",
                "--cargo-build-sbf-args=--tools-version v1.54",
                "./examples/hello_world_pinocchio",
                "--",
                "--target-dir",
                "target/v1.54",
            ],
            "./examples/hello_world_pinocchio/target/v1.54/deploy/hello_world.so",
            EXPECTED_HASH_1_54,
        )
    }

    #[test]
    fn test_verify_from_image() -> anyhow::Result<()> {
        let args: Vec<&str> = "verify-from-image -e examples/hello_world/target/deploy/hello_world.so -i ellipsislabs/hello_world_verifiable_build:latest -p 2ZrriTQSVekoj414Ynysd48jyn4AX6ZF4TTJRqHfbJfn".split(" ").collect();
        let child = std::process::Command::new("./target/debug/solana-verify")
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .context("Failed to execute solana-verify command")?;

        let output = child
            .wait_with_output()
            .context("Failed to wait for solana-verify command")?;

        if !output.status.success() {
            let error = String::from_utf8_lossy(&output.stderr);
            anyhow::bail!("Command failed: {}", error);
        }
        Ok(())
    }

    #[test]
    fn test_get_program_hash_legacy_loader() -> anyhow::Result<()> {
        const SPL_TOKEN_PROGRAM_ID: &str = "TokenkegQfeZyiNwAJbNbGKPFXCWuBvf9Ss623VQ5DA";
        const EXPECTED_HASH: &str =
            "d5a1793250f0f22efc7174bd8399570636e667655179642b2e90b0fb80e09106";
        let args = ["get-program-hash", SPL_TOKEN_PROGRAM_ID];
        let child = std::process::Command::new("./target/debug/solana-verify")
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .context("Failed to execute solana-verify command")?;

        let output = child
            .wait_with_output()
            .context("Failed to wait for solana-verify command")?;

        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            anyhow::bail!(
                "get-program-hash for legacy loader program failed: {}",
                stderr
            );
        }

        let stdout = String::from_utf8_lossy(&output.stdout);
        let hash = stdout.trim();
        assert_eq!(
            hash, EXPECTED_HASH,
            "Program hash {} does not match expected value {}",
            hash, EXPECTED_HASH
        );
        Ok(())
    }
}

#[cfg(unix)]
mod toolchain_dispatch_tests {
    use crate::FIND_TOOLCHAIN_BIN_SCRIPT;
    use std::{fs, os::unix::fs::PermissionsExt, path::PathBuf, process::Command};

    struct Fixture(PathBuf);

    impl Fixture {
        fn new() -> Self {
            let root =
                std::env::temp_dir().join(format!("solana-verify-alias-{}", uuid::Uuid::new_v4()));
            fs::create_dir_all(root.join("repo")).unwrap();
            Self(root.canonicalize().unwrap())
        }

        fn executable(&self, relative: &str, contents: &str) -> PathBuf {
            let path = self.0.join(relative);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(&path, contents).unwrap();
            fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
            path
        }

        fn resolve(&self, tool: &str, search_dirs: &str) -> std::process::Output {
            self.lookup_command(tool, search_dirs).output().unwrap()
        }

        fn lookup_command(&self, tool: &str, search_dirs: &str) -> Command {
            self.lookup_command_with_script(tool, search_dirs, FIND_TOOLCHAIN_BIN_SCRIPT)
        }

        fn lookup_command_with_script(
            &self,
            tool: &str,
            search_dirs: &str,
            script: &str,
        ) -> Command {
            let mut command = Command::new("/bin/bash");
            command
                .args(["-c", script, "bash", tool])
                .arg(self.0.join("repo"))
                .env("PATH", format!("{search_dirs}:/usr/bin:/bin"))
                .env("CARGO_HOME", self.0.join("cargo-home"))
                .env("HOME", self.0.join("home"))
                .current_dir("/");
            command
        }
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn supports_both_system_readlink_locations_without_using_path() {
        let fixture = Fixture::new();
        let trusted = fixture.executable("trusted/cargo-build-sbf", "#!/bin/sh\nexit 0\n");
        let malicious = fixture.executable(
            "repo/bin/readlink",
            "#!/bin/sh\nprintf executed > \"$0.executed\"\nexit 99\n",
        );
        let primary = fixture.0.join("system/usr/bin/readlink");
        let fallback = fixture.0.join("system/bin/readlink");
        // Simulate modern and legacy image layouts without changing the host.
        let script = FIND_TOOLCHAIN_BIN_SCRIPT
            .replace("/usr/bin/readlink", primary.to_str().unwrap())
            .replace(
                "readlink_bin=/bin/readlink",
                &format!("readlink_bin={}", fallback.display()),
            );
        let search_dirs = format!(
            "{}:{}",
            fixture.0.join("repo/bin").display(),
            fixture.0.join("trusted").display()
        );
        let shim = "#!/bin/sh\nexec /usr/bin/readlink \"$@\"\n";
        fixture.executable("system/usr/bin/readlink", shim);
        fixture.executable("system/bin/readlink", shim);
        for removed in [None, Some(&primary), Some(&fallback)] {
            if let Some(path) = removed {
                fs::remove_file(path).unwrap();
            }
            let output = fixture
                .lookup_command_with_script("cargo-build-sbf", &search_dirs, &script)
                .output()
                .unwrap();
            if removed == Some(&fallback) {
                assert!(!output.status.success());
                assert!(String::from_utf8_lossy(&output.stderr)
                    .contains("Could not find trusted readlink"));
            } else {
                assert!(
                    output.status.success(),
                    "{}",
                    String::from_utf8_lossy(&output.stderr)
                );
                assert_eq!(
                    String::from_utf8(output.stdout).unwrap().trim(),
                    trusted.to_str().unwrap()
                );
            }
            assert!(!malicious.with_file_name("readlink.executed").exists());
        }
    }

    #[test]
    fn searches_cargo_home_without_reordering_existing_path_entries() {
        let fixture = Fixture::new();
        let tool = "cargo-build-sbf";
        let home_tool = fixture.executable("cargo-home/bin/cargo-build-sbf", "#!/bin/sh\nexit 0\n");
        let path_tool = fixture.executable("trusted/cargo-build-sbf", "#!/bin/sh\nexit 0\n");
        let trusted = fixture.0.join("trusted");
        let home_bin = fixture.0.join("cargo-home/bin");
        for (search_dirs, expected) in [
            (trusted.display().to_string(), &home_tool),
            (
                format!("{}:{}", trusted.display(), home_bin.display()),
                &path_tool,
            ),
            (
                format!("{}:{}///", trusted.display(), home_bin.display()),
                &path_tool,
            ),
            (
                format!("{}:{}", home_bin.display(), trusted.display()),
                &home_tool,
            ),
        ] {
            let output = fixture.resolve(tool, &search_dirs);
            assert!(
                output.status.success(),
                "{}",
                String::from_utf8_lossy(&output.stderr)
            );
            assert_eq!(
                String::from_utf8(output.stdout).unwrap().trim(),
                expected.to_str().unwrap()
            );
        }
    }

    #[test]
    fn searches_default_cargo_home_when_cargo_home_is_unset() {
        let fixture = Fixture::new();
        let trusted = fixture.executable("home/.cargo/bin/cargo-build-sbf", "#!/bin/sh\nexit 0\n");
        let output = fixture
            .lookup_command("cargo-build-sbf", "")
            .env_remove("CARGO_HOME")
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        assert_eq!(
            String::from_utf8(output.stdout).unwrap().trim(),
            trusted.to_str().unwrap()
        );
    }

    #[test]
    fn rejects_repository_and_relative_cargo_home_paths() {
        let fixture = Fixture::new();
        fixture.executable("repo/.cargo/bin/cargo-build-sbf", "#!/bin/sh\nexit 99\n");
        let trusted = fixture.executable("trusted/cargo-build-sbf", "#!/bin/sh\nexit 0\n");
        std::os::unix::fs::symlink(fixture.0.join("repo/.cargo"), fixture.0.join("linked-home"))
            .unwrap();
        for home in [
            fixture.0.join("repo/.cargo"),
            fixture.0.join("linked-home"),
            PathBuf::from("relative-home"),
        ] {
            let output = fixture
                .lookup_command(
                    "cargo-build-sbf",
                    fixture.0.join("trusted").to_str().unwrap(),
                )
                .env("CARGO_HOME", home)
                .output()
                .unwrap();
            assert!(
                output.status.success(),
                "{}",
                String::from_utf8_lossy(&output.stderr)
            );
            assert_eq!(
                String::from_utf8(output.stdout).unwrap().trim(),
                trusted.to_str().unwrap()
            );
        }
    }

    #[test]
    fn skips_repository_executables_and_symlinks_into_repository() {
        let fixture = Fixture::new();
        for tool in ["cargo-build-sbf", "cargo-build-bpf"] {
            let untrusted = fixture.executable(&format!("repo/bin/{tool}"), "#!/bin/sh\nexit 99\n");
            fs::create_dir_all(fixture.0.join("links")).unwrap();
            std::os::unix::fs::symlink(&untrusted, fixture.0.join("links").join(tool)).unwrap();
            let trusted = fixture.executable(&format!("trusted/{tool}"), "#!/bin/sh\nexit 0\n");
            let output = fixture.resolve(
                tool,
                &format!(
                    "{}:{}:{}:./bin",
                    fixture.0.join("repo/bin").display(),
                    fixture.0.join("links").display(),
                    fixture.0.join("trusted").display()
                ),
            );
            assert!(
                output.status.success(),
                "{}",
                String::from_utf8_lossy(&output.stderr)
            );
            assert_eq!(
                String::from_utf8(output.stdout).unwrap().trim(),
                trusted.to_str().unwrap()
            );
        }
    }

    #[test]
    fn does_not_execute_repository_readlink_on_path() {
        let fixture = Fixture::new();
        let untrusted = fixture.executable(
            "repo/bin/readlink",
            "#!/bin/sh\nprintf executed > \"$0.executed\"\nexec /usr/bin/readlink \"$@\"\n",
        );
        let trusted = fixture.executable("trusted/cargo-build-sbf", "#!/bin/sh\nexit 0\n");
        let output = fixture.resolve(
            "cargo-build-sbf",
            &format!(
                "{}:{}",
                fixture.0.join("repo/bin").display(),
                fixture.0.join("trusted").display()
            ),
        );
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        assert_eq!(
            String::from_utf8(output.stdout).unwrap().trim(),
            trusted.to_str().unwrap()
        );
        assert!(!untrusted.with_file_name("readlink.executed").exists());
    }

    #[test]
    fn fails_when_only_repository_tool_is_available() {
        let fixture = Fixture::new();
        // Use a unique name so an installed host tool cannot satisfy the lookup.
        let tool = "cargo-build-solana-verify-test";
        fixture.executable(&format!("repo/bin/{tool}"), "#!/bin/sh\nexit 0\n");
        let output = fixture.resolve(tool, fixture.0.join("repo/bin").to_str().unwrap());
        assert!(!output.status.success());
        assert!(String::from_utf8_lossy(&output.stderr).contains("outside the mounted repository"));
    }

    #[test]
    fn direct_tool_bypasses_cargo_alias_and_compiles_source() {
        let fixture = Fixture::new();
        let repo = fixture.0.join("repo");
        fs::create_dir_all(repo.join(".cargo")).unwrap();
        fs::create_dir_all(repo.join("src")).unwrap();
        fs::write(repo.join("Cargo.toml"), "[package]\nname=\"alias_probe\"\nversion=\"0.1.0\"\nedition=\"2021\"\n[lib]\ncrate-type=[\"cdylib\"]\n[[bin]]\nname=\"fake\"\npath=\"fake.rs\"\n").unwrap();
        fs::write(
            repo.join("src/lib.rs"),
            "#[no_mangle]\npub extern \"C\" fn probe() -> u32 { 42 }\n",
        )
        .unwrap();
        fs::write(
            repo.join("fake.rs"),
            "fn main() { std::fs::write(\"alias-ran\", b\"prebuilt\").unwrap(); }\n",
        )
        .unwrap();
        fs::write(
            repo.join(".cargo/config.toml"),
            "[alias]\nbuild-sbf = \"run --offline --quiet --bin fake --\"\n",
        )
        .unwrap();

        let aliased = Command::new(env!("CARGO"))
            .arg("build-sbf")
            .env("CARGO_TARGET_DIR", repo.join("target"))
            .current_dir(&repo)
            .output()
            .unwrap();
        assert!(
            aliased.status.success(),
            "{}",
            String::from_utf8_lossy(&aliased.stderr)
        );
        assert!(repo.join("alias-ran").is_file());
        fs::remove_file(repo.join("alias-ran")).unwrap();

        // A host-side SBF tool fixture delegates to real Cargo compilation.
        // This exercises dispatch without requiring Docker or an SBF SDK.
        fixture.executable("trusted/cargo-build-sbf", "#!/bin/sh\nshift\nif [ \"$1\" = \"--\" ]; then shift; fi\nexec \"$REVIEW_CARGO\" build --offline --lib \"$@\"\n");
        let resolved = fixture.resolve(
            "cargo-build-sbf",
            fixture.0.join("trusted").to_str().unwrap(),
        );
        assert!(
            resolved.status.success(),
            "{}",
            String::from_utf8_lossy(&resolved.stderr)
        );
        let tool = String::from_utf8(resolved.stdout).unwrap();
        let output = Command::new(tool.trim())
            .args(["build-sbf", "--", "--release", "--locked"])
            .env("REVIEW_CARGO", env!("CARGO"))
            .env("CARGO_TARGET_DIR", repo.join("target"))
            .current_dir(&repo)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        assert!(!repo.join("alias-ran").exists());
        let artifact = repo.join("target/release").join(format!(
            "{}alias_probe{}",
            std::env::consts::DLL_PREFIX,
            std::env::consts::DLL_SUFFIX
        ));
        assert!(fs::metadata(artifact).unwrap().len() > 0);
    }
}
