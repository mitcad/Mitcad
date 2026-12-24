// SPDX-License-Identifier: MIT
//! `mitcad-release`: signs a release's downloads and writes its update
//! manifest (`docs/updates.md`). The private key never comes on the command
//! line: it is read from the environment at release time.

use std::collections::BTreeMap;
use std::env;
use std::fs;
use std::path::Path;
use std::process::ExitCode;

use mitcad_update::{
    BrowserPackage, MANIFEST_FORMAT, MANIFEST_VALIDITY_DAYS, Manifest, TRIAL_MANIFEST_FORMAT,
    TRIAL_VALIDITY_DAYS, TrialManifest, TrustedKeys, assess, date_text, parse_date, parse_version,
    public_key, sign_browser_package, sign_file, sign_trial_file, signing_key, today,
};

const USAGE: &str = "\
Usage:
  mitcad-release public-key
      Prints the public key of the release key (to build into MitCad).
  mitcad-release manifest --version VERSION --notes URL [--date YYYY-MM-DD]
                          [--expires YYYY-MM-DD]
                          [--asset PLATFORM FILE URL]...
                          [--keep-browser MANIFEST]
                          [--browser PLATFORM ABI VERSION CEF FINGERPRINT FILE URL]...
                          --out FILE
      Signs each file as the download for its platform (windows-x64,
      linux-x64) at URL and writes the signed manifest. The date defaults
      to today (UTC), the expiry to 90 days from today. --keep-browser
      takes the web browser component's packages of an earlier release's
      manifest (checked against the release key) into this one;
      --browser signs a new package (mitcad#1579), which replaces a kept
      one of the same platform and interface (ABI).
  mitcad-release renew --manifest FILE [--expires YYYY-MM-DD] --out FILE
      Signs a release's manifest again with a new expiry (90 days from
      today by default), after checking it against the release key; run it
      for the latest release before its manifest expires.
  mitcad-release verify --manifest FILE --key PUBLIC-KEY [--asset PLATFORM FILE]...
                        [--browser PLATFORM ABI VERSION FILE]...
      Checks a manifest and files against a public key.
  mitcad-release browser --manifest FILE --key PUBLIC-KEY --platform PLATFORM --abi ABI
      Prints the browser package of the platform and interface the
      manifest lists (version, CEF, fingerprint, URL), or nothing.
  mitcad-release trial-public-key
      Prints the public key of the trial key (packaging/trial-key.txt).
  mitcad-release trial-manifest --channel NAME --version VERSION
                                --kind prerelease|untested --base RELEASE
                                [--date YYYY-MM-DD] [--expires YYYY-MM-DD]
                                [--asset PLATFORM FILE]... --out FILE
      Signs each file as the trial's file for its platform and writes the
      signed manifest of a trial version for its MitCad Cloud channel
      (mitcad#5973). RELEASE is the release the trial was made from; the
      expiry defaults to 30 days from today.
  mitcad-release trial-verify --manifest FILE --channel NAME --key PUBLIC-KEY
                              [--asset PLATFORM FILE]...
      Checks a trial manifest and files against a public key.

The release key (64 hex digits, the Ed25519 seed; for example from
`openssl rand -hex 32`) is MITCAD_RELEASE_KEY, or the content of the file
MITCAD_RELEASE_KEY_FILE names. The trial key, another key, is
MITCAD_TRIAL_KEY or the file MITCAD_TRIAL_KEY_FILE names; only the trial-
commands use it, and they never use the release key.";

enum Failure {
    Usage(String),
    Error(String),
}

fn error(message: impl ToString) -> Failure {
    Failure::Error(message.to_string())
}

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    match run(&args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(Failure::Usage(message)) => {
            eprintln!("mitcad-release: {message}\n\n{USAGE}");
            ExitCode::from(2)
        }
        Err(Failure::Error(message)) => {
            eprintln!("mitcad-release: {message}");
            ExitCode::FAILURE
        }
    }
}

fn run(args: &[String]) -> Result<(), Failure> {
    let Some((command, rest)) = args.split_first() else {
        return Err(Failure::Usage("no command".into()));
    };
    match command.as_str() {
        "public-key" if rest.is_empty() => {
            println!("{}", public_key(&release_key()?));
            Ok(())
        }
        "manifest" => manifest(rest),
        "renew" => renew(rest),
        "verify" => verify(rest),
        "browser" => browser(rest),
        "trial-public-key" if rest.is_empty() => {
            println!("{}", public_key(&trial_key()?));
            Ok(())
        }
        "trial-manifest" => trial_manifest(rest),
        "trial-verify" => trial_verify(rest),
        "help" | "--help" | "-h" => {
            println!("{USAGE}");
            Ok(())
        }
        _ => Err(Failure::Usage(format!(
            "unknown command '{}'",
            args.join(" ")
        ))),
    }
}

/// The private release key from the environment.
fn release_key() -> Result<ed25519_dalek::SigningKey, Failure> {
    key_from("MITCAD_RELEASE_KEY", "MITCAD_RELEASE_KEY_FILE", "release")
}

/// The private trial key from the environment: variables of its own, so
/// that neither key signs the other's manifests by accident.
fn trial_key() -> Result<ed25519_dalek::SigningKey, Failure> {
    key_from("MITCAD_TRIAL_KEY", "MITCAD_TRIAL_KEY_FILE", "trial")
}

fn key_from(
    variable: &str,
    file_variable: &str,
    kind: &str,
) -> Result<ed25519_dalek::SigningKey, Failure> {
    let text = if let Some(key) = env::var_os(variable).filter(|v| !v.is_empty()) {
        key.into_string()
            .map_err(|_| error(format!("{variable} is not text")))?
    } else if let Some(path) = env::var_os(file_variable).filter(|v| !v.is_empty()) {
        fs::read_to_string(&path).map_err(|e| {
            error(format!(
                "cannot read the key file {}: {e}",
                Path::new(&path).display()
            ))
        })?
    } else {
        return Err(error(format!(
            "no {kind} key: set {variable} or {file_variable}"
        )));
    };
    signing_key(&text).map_err(error)
}

/// The options: `--name value...` with as many values as `arity` says.
fn options<'a>(
    args: &'a [String],
    arity: &[(&str, usize)],
) -> Result<Vec<(&'a str, &'a [String])>, Failure> {
    let mut found = Vec::new();
    let mut rest = args;
    while let Some((name, tail)) = rest.split_first() {
        let Some(&(_, count)) = arity.iter().find(|(option, _)| option == name) else {
            return Err(Failure::Usage(format!("unknown option '{name}'")));
        };
        if tail.len() < count {
            return Err(Failure::Usage(format!("{name} needs {count} value(s)")));
        }
        found.push((name.as_str(), &tail[..count]));
        rest = &tail[count..];
    }
    Ok(found)
}

fn single<'a>(found: &[(&str, &'a [String])], name: &str) -> Option<&'a str> {
    found
        .iter()
        .rev()
        .find(|(option, _)| *option == name)
        .map(|(_, values)| values[0].as_str())
}

fn manifest(args: &[String]) -> Result<(), Failure> {
    let found = options(
        args,
        &[
            ("--version", 1),
            ("--notes", 1),
            ("--date", 1),
            ("--expires", 1),
            ("--asset", 3),
            ("--keep-browser", 1),
            ("--browser", 7),
            ("--out", 1),
        ],
    )?;
    let required = |name: &str| {
        single(&found, name).ok_or_else(|| Failure::Usage(format!("{name} is required")))
    };
    let version = parse_version(required("--version")?)
        .map_err(error)?
        .to_string();
    let notes = required("--notes")?;
    let out = required("--out")?;
    let date = match single(&found, "--date") {
        Some(date) => date.to_string(),
        None => date_text(today()),
    };
    let expires = expiry(&found, MANIFEST_VALIDITY_DAYS)?;
    let key = release_key()?;
    let mut assets = BTreeMap::new();
    for (_, values) in found.iter().filter(|(option, _)| *option == "--asset") {
        let (platform, file, url) = (&values[0], Path::new(&values[1]), &values[2]);
        let asset = sign_file(&version, platform, file, url, &key).map_err(error)?;
        println!(
            "{platform}: {} ({} bytes, SHA-256 {})",
            file.display(),
            asset.size,
            asset.sha256
        );
        assets.insert(platform.clone(), asset);
    }
    let browser = browser_packages(&found, &key)?;
    let manifest = Manifest {
        format: MANIFEST_FORMAT,
        version,
        date,
        expires: Some(expires),
        notes: notes.to_string(),
        assets,
        browser,
    };
    write_signed(&manifest, &key, out)
}

/// The browser component's packages of the manifest (mitcad#1579): those
/// of `--keep-browser`'s manifest, then each `--browser` signed, which
/// replaces a kept one of the same platform and interface.
fn browser_packages(
    found: &[(&str, &[String])],
    key: &ed25519_dalek::SigningKey,
) -> Result<Vec<BrowserPackage>, Failure> {
    let mut packages: Vec<BrowserPackage> = Vec::new();
    if let Some(path) = single(found, "--keep-browser") {
        let data = fs::read(path).map_err(|e| error(format!("cannot read {path}: {e}")))?;
        let earlier = Manifest::read(&data, &TrustedKeys::parse(&public_key(key)).map_err(error)?)
            .map_err(|e| error(format!("{path}: {e}")))?;
        for package in earlier.browser {
            println!(
                "browser {} (interface {}): kept {} (CEF {})",
                package.platform, package.abi, package.version, package.cef
            );
            packages.push(package);
        }
    }
    for (_, values) in found.iter().filter(|(option, _)| *option == "--browser") {
        let abi: u32 = values[1].parse().map_err(|_| {
            Failure::Usage(format!("--browser: '{}' is no interface number", values[1]))
        })?;
        let file = Path::new(&values[5]);
        let package = sign_browser_package(
            &values[0], abi, &values[2], &values[3], &values[4], file, &values[6], key,
        )
        .map_err(error)?;
        println!(
            "browser {} (interface {}): {} {} (CEF {}, {} bytes, SHA-256 {})",
            package.platform,
            package.abi,
            package.version,
            file.display(),
            package.cef,
            package.size,
            package.sha256
        );
        packages.retain(|p| !(p.platform == package.platform && p.abi == package.abi));
        packages.push(package);
    }
    Ok(packages)
}

/// The browser package a manifest lists for a platform and interface
/// (mitcad#1579): what the release tooling compares its fingerprint with.
fn browser(args: &[String]) -> Result<(), Failure> {
    let found = options(
        args,
        &[
            ("--manifest", 1),
            ("--key", 1),
            ("--platform", 1),
            ("--abi", 1),
        ],
    )?;
    let required = |name: &str| {
        single(&found, name).ok_or_else(|| Failure::Usage(format!("{name} is required")))
    };
    let path = required("--manifest")?;
    let keys = TrustedKeys::parse(required("--key")?).map_err(error)?;
    let abi: u32 = required("--abi")?
        .parse()
        .map_err(|_| Failure::Usage("--abi takes a number".into()))?;
    let data = fs::read(path).map_err(|e| error(format!("cannot read {path}: {e}")))?;
    let manifest = Manifest::read(&data, &keys).map_err(|e| error(format!("{path}: {e}")))?;
    if let Some(package) = manifest.browser_for(required("--platform")?, abi) {
        println!("version {}", package.version);
        println!("cef {}", package.cef);
        println!("fingerprint {}", package.fingerprint);
        println!("url {}", package.url);
    }
    Ok(())
}

/// `--expires`, checked, or `days` from today.
fn expiry(found: &[(&str, &[String])], days: i64) -> Result<String, Failure> {
    match single(found, "--expires") {
        Some(date) if parse_date(date).is_some() => Ok(date.to_string()),
        Some(date) => Err(Failure::Usage(format!(
            "--expires takes a date YYYY-MM-DD, not '{date}'"
        ))),
        None => Ok(date_text(today() + days)),
    }
}

/// Signs `manifest` with `key` and writes it to `out`, once the
/// application's checks accept it.
fn write_signed(
    manifest: &Manifest,
    key: &ed25519_dalek::SigningKey,
    out: &str,
) -> Result<(), Failure> {
    let signed = manifest.signed(key);
    // Signed is not enough: what the application reads must pass its checks.
    Manifest::read(
        signed.as_bytes(),
        &TrustedKeys::parse(&public_key(key)).map_err(error)?,
    )
    .map_err(error)?;
    fs::write(out, signed).map_err(|e| error(format!("cannot write {out}: {e}")))?;
    println!(
        "{out}: MitCad {} signed with {}, expires {}",
        manifest.version,
        public_key(key),
        manifest.expires.as_deref().unwrap_or("never")
    );
    Ok(())
}

/// The latest release's manifest signed again with a new expiry: its
/// version, date, notes and downloads as they are, after its signature
/// is checked against the release key.
fn renew(args: &[String]) -> Result<(), Failure> {
    let found = options(args, &[("--manifest", 1), ("--expires", 1), ("--out", 1)])?;
    let required = |name: &str| {
        single(&found, name).ok_or_else(|| Failure::Usage(format!("{name} is required")))
    };
    let path = required("--manifest")?;
    let out = required("--out")?;
    let expires = expiry(&found, MANIFEST_VALIDITY_DAYS)?;
    let key = release_key()?;
    let data = fs::read(path).map_err(|e| error(format!("cannot read {path}: {e}")))?;
    let mut manifest = Manifest::read(
        &data,
        &TrustedKeys::parse(&public_key(&key)).map_err(error)?,
    )
    .map_err(|e| error(format!("{path}: {e}")))?;
    manifest.expires = Some(expires);
    write_signed(&manifest, &key, out)
}

fn verify(args: &[String]) -> Result<(), Failure> {
    let found = options(
        args,
        &[
            ("--manifest", 1),
            ("--key", 1),
            ("--asset", 2),
            ("--browser", 4),
            ("--current", 1),
        ],
    )?;
    let path = single(&found, "--manifest")
        .ok_or_else(|| Failure::Usage("--manifest is required".into()))?;
    let keys = TrustedKeys::parse(
        single(&found, "--key").ok_or_else(|| Failure::Usage("--key is required".into()))?,
    )
    .map_err(error)?;
    let data = fs::read(path).map_err(|e| error(format!("cannot read {path}: {e}")))?;
    let manifest = Manifest::read(&data, &keys).map_err(error)?;
    println!(
        "{path}: MitCad {} of {}, expires {}, signature good",
        manifest.version,
        manifest.date,
        manifest.expires.as_deref().unwrap_or("never")
    );
    if manifest.expired_on(today()) {
        println!("{path}: expired: renew it (mitcad-release renew)");
    }
    for (_, values) in found.iter().filter(|(option, _)| *option == "--asset") {
        manifest
            .verify_file(&values[0], Path::new(&values[1]), &keys)
            .map_err(|e| error(format!("{}: {e}", values[1])))?;
        println!("{}: {} download good", values[1], values[0]);
    }
    for (_, values) in found.iter().filter(|(option, _)| *option == "--browser") {
        let abi: u32 = values[1].parse().map_err(|_| {
            Failure::Usage(format!("--browser: '{}' is no interface number", values[1]))
        })?;
        manifest
            .verify_browser_file(&values[0], abi, &values[2], Path::new(&values[3]), &keys)
            .map_err(|e| error(format!("{}: {e}", values[3])))?;
        println!(
            "{}: browser {} for {} (interface {abi}) good",
            values[3], values[2], values[0]
        );
    }
    if let Some(current) = single(&found, "--current") {
        let status =
            assess(&manifest, current, mitcad_update::Channel::Stable, "").map_err(error)?;
        println!("for {current}: {status:?}");
    }
    Ok(())
}

/// A trial version's manifest, signed with the trial key (mitcad#5973).
fn trial_manifest(args: &[String]) -> Result<(), Failure> {
    let found = options(
        args,
        &[
            ("--channel", 1),
            ("--version", 1),
            ("--kind", 1),
            ("--base", 1),
            ("--date", 1),
            ("--expires", 1),
            ("--asset", 2),
            ("--out", 1),
        ],
    )?;
    let required = |name: &str| {
        single(&found, name).ok_or_else(|| Failure::Usage(format!("{name} is required")))
    };
    let channel = required("--channel")?.to_string();
    let version = required("--version")?.to_string();
    let kind = match required("--kind")? {
        "prerelease" => mitcad_appinfo::TrialKind::Prerelease,
        "untested" => mitcad_appinfo::TrialKind::Untested,
        other => {
            return Err(Failure::Usage(format!(
                "--kind takes prerelease or untested, not '{other}'"
            )));
        }
    };
    let base = required("--base")?.to_string();
    let out = required("--out")?;
    let date = match single(&found, "--date") {
        Some(date) => date.to_string(),
        None => date_text(today()),
    };
    let expires = expiry(&found, TRIAL_VALIDITY_DAYS)?;
    let key = trial_key()?;
    let mut assets = BTreeMap::new();
    for (_, values) in found.iter().filter(|(option, _)| *option == "--asset") {
        let (platform, file) = (&values[0], Path::new(&values[1]));
        let asset = sign_trial_file(&channel, &version, platform, file, &key).map_err(error)?;
        println!(
            "{platform}: {} ({} bytes, SHA-256 {})",
            asset.name, asset.size, asset.sha256
        );
        assets.insert(platform.clone(), asset);
    }
    let manifest = TrialManifest {
        format: TRIAL_MANIFEST_FORMAT,
        channel,
        version,
        kind,
        date,
        expires,
        base,
        assets,
    };
    let signed = manifest.signed(&key);
    // What the application reads must pass its checks.
    let trusted = TrustedKeys::parse(&public_key(&key)).map_err(error)?;
    TrialManifest::read(signed.as_bytes(), &trusted, &manifest.channel).map_err(error)?;
    fs::write(out, signed).map_err(|e| error(format!("cannot write {out}: {e}")))?;
    println!(
        "{out}: MitCad Trial {} {} signed with {}, expires {}",
        manifest.channel,
        manifest.version,
        public_key(&key),
        manifest.expires
    );
    Ok(())
}

fn trial_verify(args: &[String]) -> Result<(), Failure> {
    let found = options(
        args,
        &[
            ("--manifest", 1),
            ("--channel", 1),
            ("--key", 1),
            ("--asset", 2),
        ],
    )?;
    let required = |name: &str| {
        single(&found, name).ok_or_else(|| Failure::Usage(format!("{name} is required")))
    };
    let path = required("--manifest")?;
    let channel = required("--channel")?;
    let keys = TrustedKeys::parse(required("--key")?).map_err(error)?;
    let data = fs::read(path).map_err(|e| error(format!("cannot read {path}: {e}")))?;
    let manifest = TrialManifest::read(&data, &keys, channel).map_err(error)?;
    println!(
        "{path}: MitCad Trial {channel} {} of {}, expires {}, signature good",
        manifest.version, manifest.date, manifest.expires
    );
    for (_, values) in found.iter().filter(|(option, _)| *option == "--asset") {
        manifest
            .verify_file(&values[0], Path::new(&values[1]), &keys)
            .map_err(|e| error(format!("{}: {e}", values[1])))?;
        println!("{}: {} file good", values[1], values[0]);
    }
    Ok(())
}
