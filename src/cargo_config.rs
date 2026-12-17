use anyhow::{anyhow, bail};
use std::{
    fs,
    path::{Path, PathBuf},
};

// Tables that let a repository swap sources or enable unstable behavior.
const REFUSED_TABLES: &[&str] = &["host", "include", "patch", "paths", "source", "unstable"];

const REFUSED_ENV_PREFIXES: &[&str] = &[
    "CARGO",
    "DYLD_",
    "LD_",
    "RUSTC",
    "RUSTDOC",
    "RUSTFLAGS",
    "RUSTUP_",
];

// C toolchain variables read by build-script helpers such as the `cc` crate.
const REFUSED_ENV_TOOLS: &[&str] = &["AR", "CC", "CXX", "LD", "RANLIB"];

const REFUSED_BUILD_KEYS: &[&str] = &[
    "rustc",
    "rustc-wrapper",
    "rustc-workspace-wrapper",
    "rustdoc",
    "target-dir",
];

const REFUSED_RUSTFLAG_PATTERNS: &[&str] = &["linker", "codegen-backend", "llvm-plugins"];

/// Refuses repository Cargo config that can replace the compiler, linker,
/// dependency sources or output directory used by the verified build.
pub fn check_repository_cargo_config(mount_path: &Path) -> anyhow::Result<()> {
    let mut problems = Vec::new();
    for file in find_cargo_config_files(&mount_path.canonicalize()?)? {
        let contents = fs::read_to_string(&file)
            .map_err(|e| anyhow!("Failed to read {}: {e}", file.display()))?;
        let config: toml::Table = contents
            .parse()
            .map_err(|e| anyhow!("Failed to parse {}: {e}", file.display()))?;
        for key in refused_keys(&config) {
            problems.push(format!("{}: {key}", file.display()));
        }
    }
    if !problems.is_empty() {
        bail!(
            "Repository Cargo config sets options that are not allowed in verifiable builds:\n  {}",
            problems.join("\n  ")
        );
    }
    Ok(())
}

// Cargo or SBF, used in the forwarded-arg error messages.
enum ForwardedArgKind {
    Cargo,
    Sbf,
}

impl std::fmt::Display for ForwardedArgKind {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Cargo => "Cargo",
            Self::Sbf => "SBF",
        })
    }
}

/// Only forward options whose meaning cannot add unchecked configuration,
/// replace the SDK, or redirect the manifest, target, or build outputs.
pub fn check_build_args(cargo_args: &[String], sbf_args: Option<&str>) -> anyhow::Result<()> {
    validate_forwarded_args(
        cargo_args.iter().map(String::as_str),
        ForwardedArgKind::Cargo,
        &[
            "--all-features",
            "--no-default-features",
            "--offline",
            "--locked",
            "--frozen",
            "--release",
            "--verbose",
            "--quiet",
            "-v",
            "-vv",
            "-q",
        ],
        &["--features", "--jobs", "--color", "-F", "-j"],
        &[],
    )?;
    validate_forwarded_args(
        sbf_args.unwrap_or_default().split_whitespace(),
        ForwardedArgKind::Sbf,
        &[
            "--debug",
            "--dump",
            "--offline",
            "--verbose",
            "--workspace",
            "--all",
            "--no-default-features",
            "--disable-remap-cwd",
            "--force-tools-install",
            "-v",
        ],
        &["--tools-version", "--arch", "--features", "--jobs", "-j"],
        &["--features"],
    )
}

fn validate_forwarded_args<'a>(
    mut forwarded_args: impl Iterator<Item = &'a str>,
    kind: ForwardedArgKind,
    allowed_flags: &[&str],
    allowed_value_options: &[&str],
    allowed_multi_value_options: &[&str],
) -> anyhow::Result<()> {
    let mut accepting_values = false;
    while let Some(arg) = forwarded_args.next() {
        if accepting_values && !arg.starts_with('-') {
            continue;
        }
        accepting_values = false;
        if allowed_flags.contains(&arg) {
            continue;
        }
        if allowed_value_options.contains(&arg) {
            match forwarded_args.next() {
                Some(value) if !value.is_empty() && !value.starts_with('-') => {
                    accepting_values = allowed_multi_value_options.contains(&arg);
                    continue;
                }
                _ => bail!("Forwarded {kind} option `{arg}` requires a value"),
            }
        }
        if let Some((option, value)) = arg.split_once('=') {
            let multiple = allowed_multi_value_options.contains(&option);
            if allowed_value_options.contains(&option)
                && !value.is_empty()
                && (!multiple || !value.starts_with('-'))
            {
                accepting_values = multiple;
                continue;
            }
        }
        if allowed_value_options
            .iter()
            .any(|option| option.len() == 2 && arg.starts_with(option) && arg.len() > option.len())
        {
            continue;
        }
        bail!("Forwarded {kind} argument `{arg}` is not allowed in verifiable builds");
    }
    Ok(())
}

// Cargo reads config from the working directory and its ancestors, and
// cargo-build-sbf changes into each package directory it builds. Packages can
// live anywhere in the mount, so the whole tree is checked and no subtree is
// skipped; an unused nested config with a refused key still fails the build.
fn find_cargo_config_files(root: &Path) -> anyhow::Result<Vec<PathBuf>> {
    let mut files = Vec::new();
    let mut dirs = vec![root.to_path_buf()];
    while let Some(dir) = dirs.pop() {
        for entry in fs::read_dir(&dir)? {
            let entry = entry?;
            let path = entry.path();
            let file_type = entry.file_type()?;
            if entry.file_name() == ".cargo" {
                // A symlink may resolve differently inside the container.
                if file_type.is_symlink() {
                    bail!(
                        "Symlinked Cargo config directory is not allowed: {}",
                        path.display()
                    );
                }
                if file_type.is_dir() {
                    for name in ["config", "config.toml"] {
                        let file = path.join(name);
                        match fs::symlink_metadata(&file) {
                            Ok(meta) if meta.file_type().is_symlink() => bail!(
                                "Symlinked Cargo config file is not allowed: {}",
                                file.display()
                            ),
                            Ok(_) => files.push(file),
                            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                            Err(e) => return Err(e.into()),
                        }
                    }
                }
            }
            if file_type.is_dir() && entry.file_name() != ".git" {
                dirs.push(path);
            }
        }
    }
    files.sort();
    Ok(files)
}

fn refused_keys(config: &toml::Table) -> Vec<String> {
    let mut refused = Vec::new();
    for (key, value) in config {
        let key = normalize(key);
        if REFUSED_TABLES.contains(&key.as_str()) {
            refused.push(key);
            continue;
        }
        let Some(table) = value.as_table() else {
            continue;
        };
        match key.as_str() {
            "env" => {
                for name in table.keys() {
                    if is_refused_env(name) {
                        refused.push(format!("env.{name}"));
                    }
                }
            }
            "build" => {
                for (build_key, build_value) in table {
                    let build_key = normalize(build_key);
                    if REFUSED_BUILD_KEYS.contains(&build_key.as_str())
                        || (build_key == "rustflags" && has_refused_rustflag(build_value))
                    {
                        refused.push(format!("build.{build_key}"));
                    }
                }
            }
            "target" => {
                for (target, target_value) in table {
                    let Some(target_table) = target_value.as_table() else {
                        refused.push(format!("target.{target}"));
                        continue;
                    };
                    for (target_key, value) in target_table {
                        let target_key = normalize(target_key);
                        if target_key != "rustflags" || has_refused_rustflag(value) {
                            refused.push(format!("target.{target}.{target_key}"));
                        }
                    }
                }
            }
            _ => {}
        }
    }
    refused
}

fn is_refused_env(name: &str) -> bool {
    let name = name.to_ascii_uppercase();
    let tool = name
        .strip_prefix("HOST_")
        .or_else(|| name.strip_prefix("TARGET_"))
        .unwrap_or(&name);
    let tool = tool.split('_').next().unwrap_or(tool);
    name == "PATH"
        || REFUSED_ENV_PREFIXES.iter().any(|p| name.starts_with(p))
        || REFUSED_ENV_TOOLS.contains(&tool)
}

fn has_refused_rustflag(value: &toml::Value) -> bool {
    let flags: Vec<&str> = match value {
        toml::Value::String(flags) => flags.split_whitespace().collect(),
        toml::Value::Array(flags) => {
            let Some(flags) = flags
                .iter()
                .map(toml::Value::as_str)
                .collect::<Option<Vec<_>>>()
            else {
                return true;
            };
            flags
        }
        _ => return true,
    };
    flags.iter().any(|flag| {
        flag.starts_with('@')
            || REFUSED_RUSTFLAG_PATTERNS
                .iter()
                .any(|p| normalize(flag).contains(p))
    })
}

fn normalize(key: &str) -> String {
    key.replace('_', "-")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn refused(config: &str) -> Vec<String> {
        refused_keys(&config.parse().unwrap())
    }

    #[test]
    fn refuses_executable_and_source_overrides() {
        assert_eq!(
            refused("[build]\nrustc-wrapper = \"./w.sh\""),
            ["build.rustc-wrapper"]
        );
        assert_eq!(
            refused("build.rustc_workspace_wrapper = \"./w.sh\""),
            ["build.rustc-workspace-wrapper"]
        );
        assert_eq!(
            refused("[build]\ntarget-dir = \"elsewhere\""),
            ["build.target-dir"]
        );
        assert_eq!(
            refused("[target.sbf-solana-solana]\nlinker = \"./ld.sh\""),
            ["target.sbf-solana-solana.linker"]
        );
        assert_eq!(
            refused("[target.bpfel-unknown-unknown]\nrustflags = [\"-C\", \"linker=./ld.sh\"]"),
            ["target.bpfel-unknown-unknown.rustflags"]
        );
        assert_eq!(
            refused("[build]\nrustflags = \"-Zcodegen-backend=./x.so\""),
            ["build.rustflags"]
        );
        assert_eq!(
            refused("[source.crates-io]\nreplace-with = \"v\"\n[source.v]\ndirectory = \"vendor\""),
            ["source"]
        );
        assert_eq!(
            refused(
                "[env]\nLD_PRELOAD = \"./x.so\"\nPATH = \"./bin\"\nTARGET_CC = \"./cc\"\n\
                 CC_sbf_solana_solana = \"./cc\"\nRUSTC_WRAPPER = \"./w\""
            ),
            [
                "env.CC_sbf_solana_solana",
                "env.LD_PRELOAD",
                "env.PATH",
                "env.RUSTC_WRAPPER",
                "env.TARGET_CC"
            ]
        );
        assert_eq!(
            refused("[patch.crates-io]\nfoo = { path = \"foo\" }"),
            ["patch"]
        );
    }

    #[test]
    fn allows_ordinary_config() {
        assert!(refused(
            "[alias]\nb = \"build\"\n[build]\njobs = 2\nrustflags = [\"-C\", \"opt-level=3\"]\n\
             [net]\ngit-fetch-with-cli = true\n[target.sbf-solana-solana]\nrustflags = \"-Cdebuginfo=0\"\n\
             [env]\nRUST_MIN_STACK = \"8192000\"\nCFLAGS = \"-O2\"\nPROGRAM_ID = \"abc\""
        )
        .is_empty());
    }

    #[test]
    fn refuses_indirect_and_malformed_rustflags() {
        for scope in [
            "build",
            "target.sbf-solana-solana",
            "target.bpfel-unknown-unknown",
        ] {
            for flags in ["\"@compiler-options\"", "[\"@compiler-options\"]", "[1]"] {
                assert_eq!(
                    refused(&format!("[{scope}]\nrustflags = {flags}")),
                    [format!("{scope}.rustflags")]
                );
            }
        }
    }

    #[test]
    fn refuses_unchecked_forwarded_arguments() {
        for arg in [
            "--config",
            "--config=extra.toml",
            "--target-dir",
            "--manifest-path",
            "--target",
            "--package",
            "--exclude",
            "--bins",
            "--tests",
            "-Z",
            "--",
            "@compiler-options",
        ] {
            assert!(check_build_args(&[arg.to_string()], None).is_err(), "{arg}");
        }
        for args in [
            "--config=extra.toml",
            "--sbf-sdk",
            "--bpf-sdk",
            "--sbf-out-dir",
            "--bpf-out-dir",
            "--manifest-path",
            "--",
            "--tools-version",
            "--tools-version --config",
        ] {
            assert!(check_build_args(&[], Some(args)).is_err(), "{args}");
        }
        assert!(check_build_args(&["--features".to_string()], None).is_err());
        assert!(check_build_args(&["--features=".to_string()], None).is_err());
    }

    #[test]
    fn accepts_supported_build_arguments() {
        let args = [
            "--features",
            "feature-a,feature-b",
            "--jobs=2",
            "-j2",
            "--locked",
            "--offline",
        ]
        .map(str::to_string);
        check_build_args(&args, Some("--tools-version v1.47 --arch sbfv2 --jobs=2")).unwrap();
    }

    #[test]
    fn accepts_multiple_sbf_features_without_swallowing_options() {
        for args in [
            "--features feature-a feature-b",
            "--features feature-a feature-b --jobs=2",
            "--features=feature-a feature-b --verbose",
        ] {
            check_build_args(&[], Some(args)).unwrap();
        }
        for args in [
            "--features feature-a feature-b --config=extra.toml",
            "--features feature-a feature-b --manifest-path",
            "--features feature-a feature-b --",
            "--features feature-a --jobs 2 stray-value",
            "--features --jobs=2",
            "--features=--config",
            "feature-a feature-b",
        ] {
            assert!(check_build_args(&[], Some(args)).is_err(), "{args}");
        }
        let cargo_args = ["--features", "feature-a", "feature-b"].map(str::to_string);
        assert!(check_build_args(&cargo_args, None).is_err());
    }

    #[test]
    fn recorded_build_args_reject_overrides_without_running_a_build() {
        // Export and skip-build paths share this builder. No repository or
        // library discovery is needed to reject unsupported arguments.
        let repo = TempRepo::new();
        let absent = repo.0.join("absent");
        for (cargo_args, sbf_args, expected) in [
            (
                vec!["--config=extra.toml".to_string()],
                None,
                "Forwarded Cargo",
            ),
            (vec![], Some("--sbf-sdk".to_string()), "Forwarded SBF"),
            (
                vec![],
                Some("--tools-version --config".to_string()),
                "Forwarded SBF",
            ),
        ] {
            let err = crate::build_args(
                "",
                "",
                None,
                absent.to_str().unwrap(),
                None,
                false,
                None,
                sbf_args,
                cargo_args,
            )
            .unwrap_err()
            .to_string();
            assert!(err.contains(expected), "{err}");
        }
        assert!(!absent.exists());
    }

    #[test]
    fn recorded_build_args_check_repository_config_and_cleanup_clones() {
        // Both recording callers use this builder with a clone cleanup guard.
        for (path, contents, rejected_key) in [
            (
                ".cargo/config.toml",
                "[build]\nrustc-wrapper = \"./wrapper\"\n",
                Some("build.rustc-wrapper"),
            ),
            (
                "program/.cargo/config",
                "[target.sbf-solana-solana]\nlinker = \"./linker\"\n",
                Some("target.sbf-solana-solana.linker"),
            ),
            (".cargo/config.toml", "[build]\njobs = 1\n", None),
        ] {
            let repo = TempRepo::new();
            let clone_dir = repo.0.join("clone");
            let source = clone_dir.join("source");
            repo.write(&format!("clone/source/{path}"), contents);
            let result = {
                let _cleanup = crate::CloneCleanup(clone_dir.clone());
                let result = crate::build_args(
                    "",
                    "",
                    Some("program".to_string()),
                    source.to_str().unwrap(),
                    None,
                    false,
                    None,
                    None,
                    vec![],
                );
                if rejected_key.is_none() {
                    // Preserve explicit cleanup on success; dropping the guard
                    // afterward must also be safe when the clone is already gone.
                    fs::remove_dir_all(&clone_dir).unwrap();
                }
                result
            };
            if let Some(key) = rejected_key {
                let err = result.unwrap_err().to_string();
                assert!(err.contains(key), "{err}");
            } else {
                assert!(result.is_ok(), "{result:?}");
            }
            assert!(!clone_dir.exists());
            assert!(repo.0.is_dir());
        }
    }

    #[tokio::test]
    async fn export_and_skip_build_reject_overrides_before_cloning() {
        let repo = TempRepo::new();
        let repo_url = repo.0.join("absent.git").to_str().unwrap().to_string();
        let connection = crate::RpcClient::new_with_timeout(
            "http://127.0.0.1:9".to_string(),
            std::time::Duration::from_millis(1),
        );
        for (cargo_args, sbf_args, expected) in [
            (
                vec!["--config=extra.toml".to_string()],
                None,
                "Forwarded Cargo",
            ),
            (vec![], Some("--sbf-sdk".to_string()), "Forwarded SBF"),
        ] {
            let mut container_id = None;
            let mut temp_dir = None;
            let err = crate::verify_from_repo(
                String::new(),
                String::new(),
                &connection,
                repo_url.clone(),
                None,
                crate::Address::default(),
                None,
                None,
                false,
                None,
                sbf_args.clone(),
                cargo_args.clone(),
                false,
                true,
                None,
                0,
                true,
                &mut container_id,
                &mut temp_dir,
                &|_, _| {},
                None,
            )
            .await
            .unwrap_err()
            .to_string();
            assert!(err.contains(expected), "{err}");
            assert!(container_id.is_none());
            assert!(temp_dir.is_none());

            let err = crate::export_pda_tx(
                &connection,
                crate::Address::default(),
                crate::Address::default(),
                repo_url.clone(),
                String::new(),
                String::new(),
                String::new(),
                None,
                None,
                false,
                None,
                &mut temp_dir,
                crate::UiTransactionEncoding::Base64,
                sbf_args,
                cargo_args,
                0,
            )
            .await
            .unwrap_err()
            .to_string();
            assert!(err.contains(expected), "{err}");
            assert!(temp_dir.is_none());
        }
    }

    struct TempRepo(PathBuf);

    impl TempRepo {
        fn new() -> Self {
            let root =
                std::env::temp_dir().join(format!("solana-verify-config-{}", uuid::Uuid::new_v4()));
            fs::create_dir_all(&root).unwrap();
            Self(root.canonicalize().unwrap())
        }

        fn write(&self, relative: &str, contents: &str) -> PathBuf {
            let path = self.0.join(relative);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(&path, contents).unwrap();
            path
        }
    }

    impl Drop for TempRepo {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn finds_nested_and_legacy_config_files() {
        let repo = TempRepo::new();
        repo.write(".cargo/config.toml", "[build]\njobs = 1");
        repo.write("programs/a/.cargo/config", "[build]\nrustc = \"./rustc\"");
        let err = check_repository_cargo_config(&repo.0)
            .unwrap_err()
            .to_string();
        assert!(
            err.contains("programs/a/.cargo/config: build.rustc"),
            "{err}"
        );
        assert!(!err.contains(".cargo/config.toml"), "{err}");
    }

    #[test]
    fn refuses_preexisting_vendor_configuration() {
        let repo = TempRepo::new();
        repo.write(
            ".cargo/config.toml",
            "[source.crates-io]\nreplace-with = \"v\"",
        );
        assert!(check_repository_cargo_config(&repo.0)
            .unwrap_err()
            .to_string()
            .contains("source"));
    }

    #[test]
    fn build_refuses_repository_linker_before_starting_docker() {
        let repo = TempRepo::new();
        repo.write("Cargo.lock", "version = 3\n");
        repo.write(
            "programs/p/.cargo/config.toml",
            "[target.sbf-solana-solana]\nlinker = \"./ld.sh\"",
        );
        let mut container_id = None;
        let err = crate::build(
            Some(repo.0.to_str().unwrap().to_string()),
            None,
            None,
            Some("unused-image".to_string()),
            false,
            None,
            None,
            vec![],
            &mut container_id,
        )
        .unwrap_err()
        .to_string();
        assert!(err.contains("target.sbf-solana-solana.linker"), "{err}");
        assert!(container_id.is_none());
    }

    #[test]
    fn build_rejects_offline_config_and_arguments_before_subprocesses() {
        let repo = TempRepo::new();
        repo.write("Cargo.lock", "version = 3\n");
        let config = "[build]\ntarget-dir = \"elsewhere\"\n";
        let path = repo.write(".cargo/config.toml", config);
        for (cargo_args, sbf_args, expected) in [
            (vec!["--offline".to_string()], None, "build.target-dir"),
            (
                vec!["--config=extra.toml".to_string()],
                None,
                "Forwarded Cargo argument",
            ),
            (
                vec![],
                Some("--sbf-sdk".to_string()),
                "Forwarded SBF argument",
            ),
        ] {
            let mut container_id = None;
            let err = crate::build(
                Some(repo.0.to_str().unwrap().to_string()),
                None,
                None,
                Some("unused-image".to_string()),
                false,
                None,
                sbf_args,
                cargo_args,
                &mut container_id,
            )
            .unwrap_err()
            .to_string();
            assert!(err.contains(expected), "{err}");
            assert!(container_id.is_none());
            assert!(!repo.0.join("vendor").exists());
            assert_eq!(fs::read_to_string(&path).unwrap(), config);
        }

        let outside = TempRepo::new();
        outside.write("Cargo.lock", "version = 3\n");
        let mut container_id = None;
        let err = crate::build(
            Some(repo.0.to_str().unwrap().to_string()),
            Some(outside.0.to_str().unwrap().to_string()),
            None,
            Some("unused-image".to_string()),
            false,
            None,
            None,
            vec!["--offline".to_string()],
            &mut container_id,
        )
        .unwrap_err()
        .to_string();
        assert!(err.contains("Workspace must be inside"), "{err}");
        assert!(container_id.is_none());
        assert!(!outside.0.join("vendor").exists());
    }

    #[test]
    fn generated_vendor_config_is_private_and_does_not_replace_repository_config() {
        let repo = TempRepo::new();
        let contents = "[build]\njobs = 1\n";
        let original = repo.write(".cargo/config.toml", contents);
        let generated: toml::Table = "[source.crates-io]\nreplace-with = \"vendored-sources\"\n[source.vendored-sources]\ndirectory = \"vendor\"\n[source.git-dependency]\ngit = \"https://example.invalid/dependency\"\nreplace-with = \"vendored-sources\"\n".parse().unwrap();
        let config = crate::OfflineCargoConfig::new(generated, "/build/work space/vendor").unwrap();
        let directory = config.directory.clone();
        assert!(!directory.starts_with(&repo.0));
        let parsed: toml::Table = fs::read_to_string(directory.join("config.toml"))
            .unwrap()
            .parse()
            .unwrap();
        assert_eq!(
            parsed["source"]["vendored-sources"]["directory"].as_str(),
            Some("/build/work space/vendor")
        );
        assert_eq!(
            parsed["source"]["git-dependency"]["replace-with"].as_str(),
            Some("vendored-sources")
        );
        drop(config);
        assert!(!directory.exists());
        assert_eq!(fs::read_to_string(original).unwrap(), contents);
    }

    #[cfg(unix)]
    #[test]
    fn rejects_symlinked_config() {
        let repo = TempRepo::new();
        let outside = repo.write("elsewhere/config.toml", "");
        fs::create_dir_all(repo.0.join(".cargo")).unwrap();
        std::os::unix::fs::symlink(&outside, repo.0.join(".cargo/config.toml")).unwrap();
        let err = check_repository_cargo_config(&repo.0)
            .unwrap_err()
            .to_string();
        assert!(err.contains("Symlinked Cargo config file"), "{err}");

        let repo = TempRepo::new();
        std::os::unix::fs::symlink(repo.0.join("elsewhere"), repo.0.join(".cargo")).unwrap();
        let err = check_repository_cargo_config(&repo.0)
            .unwrap_err()
            .to_string();
        assert!(err.contains("Symlinked Cargo config directory"), "{err}");
    }
}
