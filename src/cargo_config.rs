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
pub fn check_repository_cargo_config(mount_path: &Path, skip: &[PathBuf]) -> anyhow::Result<()> {
    let skip: Vec<PathBuf> = skip.iter().filter_map(|p| p.canonicalize().ok()).collect();
    let mut problems = Vec::new();
    for file in find_cargo_config_files(&mount_path.canonicalize()?)? {
        if skip.contains(&file) {
            continue;
        }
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
        toml::Value::Array(flags) => flags.iter().filter_map(|flag| flag.as_str()).collect(),
        _ => return true,
    };
    flags.iter().any(|flag| {
        REFUSED_RUSTFLAG_PATTERNS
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
        let err = check_repository_cargo_config(&repo.0, &[])
            .unwrap_err()
            .to_string();
        assert!(
            err.contains("programs/a/.cargo/config: build.rustc"),
            "{err}"
        );
        assert!(!err.contains(".cargo/config.toml"), "{err}");
    }

    #[test]
    fn skips_listed_files() {
        let repo = TempRepo::new();
        let generated = repo.write(
            ".cargo/config.toml",
            "[source.crates-io]\nreplace-with = \"v\"",
        );
        check_repository_cargo_config(&repo.0, &[generated]).unwrap();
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

    #[cfg(unix)]
    #[test]
    fn rejects_symlinked_config() {
        let repo = TempRepo::new();
        let outside = repo.write("elsewhere/config.toml", "");
        fs::create_dir_all(repo.0.join(".cargo")).unwrap();
        std::os::unix::fs::symlink(&outside, repo.0.join(".cargo/config.toml")).unwrap();
        let err = check_repository_cargo_config(&repo.0, &[])
            .unwrap_err()
            .to_string();
        assert!(err.contains("Symlinked Cargo config file"), "{err}");

        let repo = TempRepo::new();
        std::os::unix::fs::symlink(repo.0.join("elsewhere"), repo.0.join(".cargo")).unwrap();
        let err = check_repository_cargo_config(&repo.0, &[])
            .unwrap_err()
            .to_string();
        assert!(err.contains("Symlinked Cargo config directory"), "{err}");
    }
}
