use std::env;
use std::ffi::OsString;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::PermissionsExt;
use std::os::unix::process::CommandExt;
use std::path::PathBuf;
use std::process::{self, Command};

// The SK data structures used here are identical in ABI majors 9 and 10.
fn provider_name(banner: &str) -> Result<&'static str, Box<dyn std::error::Error>> {
    let version = banner
        .trim_start()
        .strip_prefix("OpenSSH_")
        .ok_or("cannot identify the OpenSSH client version")?;
    let (major, rest) = version.split_once('.').ok_or("invalid OpenSSH version")?;
    let minor = rest
        .split(|c: char| !c.is_ascii_digit())
        .next()
        .unwrap_or("");
    match (major.parse::<u32>()?, minor.parse::<u32>()?) {
        (8, 9) | (9, 0) => Ok("libssh_phone_abi9.so"),
        (9, 1..) | (10.., _) => Ok("libssh_phone_abi10.so"),
        _ => Err(format!("unsupported OpenSSH version: {}", banner.trim()).into()),
    }
}

fn identity_path() -> Result<PathBuf, Box<dyn std::error::Error>> {
    let path = match env::var_os("SSH_PHONE_IDENTITY").filter(|v| !v.is_empty()) {
        Some(path) => PathBuf::from(path),
        None => {
            PathBuf::from(env::var_os("HOME").ok_or("missing HOME")?).join(".ssh/id_ecdsa_sk_phone")
        }
    };
    // ssh -i stats the literal argument, then expands it again when loading keys.
    // An escaped percent would already name a different file at the stat step.
    let path = std::path::absolute(path)?;
    let raw = path.as_os_str().as_bytes();
    if raw.contains(&b'%') || raw.windows(2).any(|w| w == b"${") {
        return Err("identity path contains % or ${, which OpenSSH expands; choose another SSH_PHONE_IDENTITY".into());
    }
    Ok(path)
}

fn run() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = env::args_os().skip(1);
    let operation = args.next().unwrap_or_default();
    let rest: Vec<_> = args.collect();
    let usage =
        "Usage: ssh-phone setup | provider | enroll | connect [ssh options] user@host [command]";
    match operation.to_str() {
        Some("setup" | "provider" | "enroll") if rest.is_empty() => (),
        Some("connect") if !rest.is_empty() => (),
        _ => {
            eprintln!("{usage}");
            process::exit(2);
        }
    }
    let exe = env::current_exe()?;
    let libdir = exe
        .parent()
        .ok_or("missing binary directory")?
        .join("../lib/openssh/ssh-phone");
    let version = Command::new("ssh")
        .arg("-V")
        .output()
        .map_err(|e| format!("cannot run ssh -V: {e}"))?;
    if !version.status.success() {
        return Err(format!("ssh -V failed: {}", version.status).into());
    }
    let provider = libdir.join(provider_name(&String::from_utf8_lossy(&version.stderr))?);
    let provider = provider
        .canonicalize()
        .map_err(|e| format!("{}: {e}", provider.display()))?;
    let transport = provider.with_file_name("ssh-phone-transport");
    let metadata = transport
        .metadata()
        .map_err(|e| format!("{}: {e}", transport.display()))?;
    if !metadata.is_file() || metadata.permissions().mode() & 0o111 == 0 {
        return Err(format!(
            "expected an executable transport at {}",
            transport.display()
        )
        .into());
    }
    if operation == "provider" {
        use std::io::Write;
        let mut out = std::io::stdout().lock();
        out.write_all(provider.as_os_str().as_bytes())?;
        out.write_all(b"\n")?;
        return Ok(());
    }
    if operation == "setup" {
        println!("Phone provider ready. Run ssh-phone enroll.");
        return Ok(());
    }
    let identity = identity_path()?;
    let mut cmd = if operation == "enroll" {
        let mut cmd = Command::new("ssh-keygen");
        cmd.arg("-w")
            .arg(provider)
            // The phone verifies the user for every signature, and the key
            // records that requirement so servers can enforce it.
            .args([
                "-t",
                "ecdsa-sk",
                "-O",
                "resident",
                "-O",
                "verify-required",
                "-f",
            ])
            .arg(identity);
        cmd
    } else {
        // OpenSSH parses -o as a config line. Quote the path as a single token.
        let mut option = b"SecurityKeyProvider=\"".to_vec();
        for &byte in provider.as_os_str().as_bytes() {
            if matches!(byte, b'\n' | b'\r') {
                return Err("newline in provider path".into());
            }
            if matches!(byte, b'"' | b'\\') {
                option.push(b'\\');
            }
            option.push(byte);
        }
        option.push(b'"');
        use std::os::unix::ffi::OsStringExt;
        let mut cmd = Command::new("ssh");
        cmd.arg("-o")
            .arg(OsString::from_vec(option))
            .args([
                "-o",
                "IdentityAgent=none",
                "-o",
                "IdentitiesOnly=yes",
                "-o",
                "PreferredAuthentications=publickey",
                "-i",
            ])
            .arg(identity)
            .args(rest);
        cmd
    };
    let error = cmd.exec();
    Err(format!(
        "cannot run {}: {error}",
        cmd.get_program().to_string_lossy()
    )
    .into())
}

fn main() {
    if let Err(e) = run() {
        eprintln!("ssh-phone: {e}");
        process::exit(1);
    }
}
