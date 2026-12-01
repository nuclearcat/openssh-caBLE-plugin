use std::env;
use std::ffi::OsString;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::process::CommandExt;
use std::path::PathBuf;
use std::process::{self, Command};

fn run() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = env::args_os().skip(1);
    let operation = args.next().unwrap_or_default();
    let rest: Vec<_> = args.collect();
    let usage = "Usage: ssh-phone setup | enroll | connect [ssh options] user@host [command]";
    match operation.to_str() {
        Some("setup" | "enroll") if rest.is_empty() => (),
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
    let provider = libdir.join("libssh_phone.so").canonicalize()?;
    if !libdir.join("ssh-phone-transport").is_file() {
        return Err("missing ssh-phone-transport in the installation".into());
    }
    if operation == "setup" {
        println!("Phone provider ready. Run ssh-phone enroll.");
        return Ok(());
    }
    let identity = match env::var_os("SSH_PHONE_IDENTITY").filter(|v| !v.is_empty()) {
        Some(path) => PathBuf::from(path),
        None => {
            PathBuf::from(env::var_os("HOME").ok_or("missing HOME")?).join(".ssh/id_ecdsa_sk_phone")
        }
    };
    let mut cmd = if operation == "enroll" {
        let mut cmd = Command::new("ssh-keygen");
        cmd.arg("-w")
            .arg(provider)
            .args(["-t", "ecdsa-sk", "-O", "resident", "-f"])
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
    Err(cmd.exec().into())
}

fn main() {
    if let Err(e) = run() {
        eprintln!("ssh-phone: {e}");
        process::exit(1);
    }
}
