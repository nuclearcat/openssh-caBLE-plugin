//! OpenSSH security-key provider ABI (sk-api.h).
mod ctap;

use ctap::Error;
use libc::{c_char, c_int, c_void};
use serde_cbor_2::Value;
use std::ffi::{CStr, OsStr};
use std::fs::File;
use std::io::{Read, Seek, Write};
use std::os::fd::FromRawFd;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::process::CommandExt;
use std::path::Path;
use std::process::{Command, Stdio};
use std::{mem, ptr, slice};

const UNSUPPORTED: c_int = -2;

// OpenSSH frees each buffer and the response structure separately with free().
// Drop cleans up partially constructed responses before ownership is transferred.
#[repr(C)]
struct Buffer {
    ptr: *mut u8,
    len: usize,
}

impl Buffer {
    fn copy(bytes: &[u8]) -> Result<Self, Error> {
        if bytes.is_empty() {
            return Ok(Self {
                ptr: ptr::null_mut(),
                len: 0,
            });
        }
        unsafe {
            let ptr = libc::malloc(bytes.len()).cast::<u8>();
            if ptr.is_null() {
                return Err("allocation failed".into());
            }
            ptr.copy_from_nonoverlapping(bytes.as_ptr(), bytes.len());
            Ok(Self {
                ptr,
                len: bytes.len(),
            })
        }
    }
}

impl Drop for Buffer {
    fn drop(&mut self) {
        unsafe {
            libc::free(self.ptr.cast());
        }
    }
}

#[repr(C)]
pub struct Enrollment {
    flags: u8,
    public_key: Buffer,
    key_handle: Buffer,
    signature: Buffer,
    attestation_cert: Buffer,
    authdata: Buffer,
}

#[repr(C)]
pub struct Assertion {
    flags: u8,
    counter: u32,
    r: Buffer,
    s: Buffer,
}

#[repr(C)]
pub struct OptionEntry {
    name: *const c_char,
    value: *const c_char,
    required: u8,
}

unsafe fn input<'a>(p: *const u8, n: usize) -> Result<&'a [u8], Error> {
    if n == 0 {
        return Ok(&[]);
    }
    if p.is_null() || n > isize::MAX as usize {
        return Err("invalid OpenSSH buffer".into());
    }
    Ok(slice::from_raw_parts(p, n))
}

unsafe fn string<'a>(p: *const c_char) -> Result<&'a str, Error> {
    if p.is_null() {
        return Err("missing OpenSSH string".into());
    }
    Ok(CStr::from_ptr(p).to_str()?)
}

unsafe fn options<'a>(
    mut options: *const *const OptionEntry,
    enroll: bool,
) -> Result<Option<&'a str>, Error> {
    let mut user = None;
    if !options.is_null() {
        while let Some(opt) = (*options).as_ref() {
            match string(opt.name)? {
                "user" if enroll => user = Some(string(opt.value)?),
                _ if opt.required != 0 => return Err("unsupported required provider option".into()),
                _ => (),
            }
            options = options.add(1);
        }
    }
    Ok(user)
}

// Locate the transport beside this loaded library, including for direct ssh -o use.
fn exchange(request: &[u8]) -> Result<Value, Error> {
    let path = unsafe {
        let mut info = mem::MaybeUninit::uninit();
        if libc::dladdr(exchange as *const c_void, info.as_mut_ptr()) == 0 {
            return Err("cannot locate phone provider".into());
        }
        let name = info.assume_init().dli_fname;
        if name.is_null() {
            return Err("missing provider filename".into());
        }
        Path::new(OsStr::from_bytes(CStr::from_ptr(name).to_bytes())).canonicalize()?
    };
    // Stage the complete request in anonymous memory before starting the
    // helper. Its exit cannot cause SIGPIPE in the calling OpenSSH process.
    let fd = unsafe { libc::memfd_create(c"ssh-phone-request".as_ptr(), libc::MFD_CLOEXEC) };
    if fd < 0 {
        return Err(std::io::Error::last_os_error().into());
    }
    let mut input = unsafe { File::from_raw_fd(fd) };
    input.write_all(request)?;
    input.rewind()?;
    let transport = path.with_file_name("ssh-phone-transport");
    let mut command = Command::new(&transport);
    command.stdin(Stdio::from(input)).stderr(Stdio::inherit());
    // ssh-sk-helper keeps its protocol pipe to ssh on inheritable descriptors.
    // Keep them out of the networked helper. Older kernels ignore the request.
    unsafe {
        command.pre_exec(|| {
            libc::syscall(
                libc::SYS_close_range,
                3 as libc::c_uint,
                libc::c_uint::MAX,
                libc::CLOSE_RANGE_CLOEXEC,
            );
            Ok(())
        });
    }
    let result = command
        .output()
        .map_err(|e| format!("cannot run {}: {e}", transport.display()))?;
    if !result.status.success() {
        return Err(format!("phone transport exited with {}", result.status).into());
    }
    let (&status, body) = result.stdout.split_first().ok_or("empty CTAP response")?;
    if status != 0 {
        return Err(format!("authenticator returned CTAP status 0x{status:02x}").into());
    }
    Ok(serde_cbor_2::from_slice(body)?)
}

// OpenSSH supplies the writable output slot and valid inputs for each ABI call.
unsafe fn respond<T>(output: *mut *mut T, operation: impl FnOnce() -> Result<T, Error>) -> c_int {
    if output.is_null() {
        return -1;
    }
    *output = ptr::null_mut();
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(operation)) {
        Ok(Ok(response)) => {
            let p = libc::malloc(mem::size_of::<T>()).cast::<T>();
            if p.is_null() {
                return -1;
            }
            p.write(response);
            *output = p;
            0
        }
        Ok(Err(e)) => {
            eprintln!("ssh-phone: {e}");
            -1
        }
        Err(_) => -1,
    }
}

#[no_mangle]
pub extern "C" fn sk_api_version() -> u32 {
    if cfg!(feature = "abi9") {
        0x00090000
    } else {
        0x000a0000
    }
}

/// # Safety
/// Arguments must satisfy the OpenSSH sk_enroll contract in sk-api.h.
#[no_mangle]
pub unsafe extern "C" fn sk_enroll(
    alg: u32,
    challenge: *const u8,
    len: usize,
    application: *const c_char,
    flags: u8,
    _pin: *const c_char,
    opts: *const *const OptionEntry,
    out: *mut *mut Enrollment,
) -> c_int {
    if alg != 0 {
        if !out.is_null() {
            *out = ptr::null_mut();
        }
        return UNSUPPORTED;
    }
    respond(out, || {
        let rp = string(application)?;
        let account = options(opts, true)?.unwrap_or("OpenSSH");
        // Give each enrollment a distinct user handle so discoverable credentials
        // on the same phone do not overwrite another computer's SSH identity.
        let mut uid = [0; 32];
        std::fs::File::open("/dev/urandom")?.read_exact(&mut uid)?;
        let request = ctap::enrollment(rp, input(challenge, len)?, account, &uid, flags)?;
        let key = ctap::credential(&exchange(&request)?, rp, flags)?;
        Ok(Enrollment {
            flags,
            public_key: Buffer::copy(&key.public_key)?,
            key_handle: Buffer::copy(&key.handle)?,
            signature: Buffer::copy(&key.signature)?,
            attestation_cert: Buffer::copy(&key.certificate)?,
            authdata: Buffer::copy(&key.authdata)?,
        })
    })
}

/// # Safety
/// Arguments must satisfy the OpenSSH sk_sign contract in sk-api.h.
#[no_mangle]
pub unsafe extern "C" fn sk_sign(
    alg: u32,
    data: *const u8,
    len: usize,
    application: *const c_char,
    key_handle: *const u8,
    key_len: usize,
    flags: u8,
    _pin: *const c_char,
    opts: *const *const OptionEntry,
    out: *mut *mut Assertion,
) -> c_int {
    if alg != 0 {
        if !out.is_null() {
            *out = ptr::null_mut();
        }
        return UNSUPPORTED;
    }
    respond(out, || {
        options(opts, false)?;
        let rp = string(application)?;
        let handle = input(key_handle, key_len)?;
        if handle.is_empty() {
            return Err("empty credential handle".into());
        }
        let request = ctap::assertion(rp, input(data, len)?, handle, flags)?;
        let signed = ctap::signed(&exchange(&request)?, rp, flags, handle)?;
        let (r, s) = signed.signature.split_bytes();
        Ok(Assertion {
            flags: signed.flags,
            counter: signed.counter,
            r: Buffer::copy(&r)?,
            s: Buffer::copy(&s)?,
        })
    })
}

/// # Safety
/// The output arguments are writable slots provided by OpenSSH.
#[no_mangle]
pub unsafe extern "C" fn sk_load_resident_keys(
    _pin: *const c_char,
    _opts: *const *const OptionEntry,
    keys: *mut *mut *mut c_void,
    count: *mut usize,
) -> c_int {
    if !keys.is_null() {
        *keys = ptr::null_mut();
    }
    if !count.is_null() {
        *count = 0;
    }
    UNSUPPORTED
}
