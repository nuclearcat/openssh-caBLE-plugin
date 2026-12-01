use p256::{ecdsa::Signature, PublicKey};
use serde_cbor_2::{self as cbor, Value};
use sha2::{Digest, Sha256};

pub type Error = Box<dyn std::error::Error>;
pub const PRESENCE: u8 = 0x01;
pub const VERIFY: u8 = 0x04;
pub const RESIDENT: u8 = 0x20;
pub const MAKE_CREDENTIAL: u8 = 1;
pub const GET_ASSERTION: u8 = 2;

fn text(s: &str) -> Value {
    Value::Text(s.to_owned())
}

fn map<const N: usize>(pairs: [(Value, Value); N]) -> Value {
    Value::Map(pairs.into_iter().collect())
}

fn entry(value: &Value, key: Value) -> Option<&Value> {
    match value {
        Value::Map(fields) => fields.get(&key),
        _ => None,
    }
}

fn bytes(value: Option<&Value>) -> Result<&[u8], Error> {
    match value {
        Some(Value::Bytes(b)) => Ok(b),
        _ => Err("missing CTAP byte string".into()),
    }
}

fn encode(command: u8, body: Value) -> Result<Vec<u8>, Error> {
    let mut request = vec![command];
    cbor::to_writer(&mut request, &body)?;
    Ok(request)
}

pub fn enrollment(
    rp: &str,
    data: &[u8],
    user: &str,
    uid: &[u8],
    flags: u8,
) -> Result<Vec<u8>, Error> {
    let account = map([
        (text("id"), Value::Bytes(uid.into())),
        (text("name"), text(user)),
        (text("displayName"), text(user)),
    ]);
    let es256 = map([
        (text("type"), text("public-key")),
        (text("alg"), (-7).into()),
    ]);
    let mut fields = vec![
        (1.into(), Value::Bytes(Sha256::digest(data).to_vec())),
        (
            2.into(),
            map([(text("id"), text(rp)), (text("name"), text(rp))]),
        ),
        (3.into(), account),
        (4.into(), Value::Array(vec![es256])),
    ];
    // Presence is implicit for makeCredential. Android rejects an explicit "up".
    let mut options = Vec::new();
    if flags & RESIDENT != 0 {
        options.push((text("rk"), true.into()));
    }
    if flags & VERIFY != 0 {
        options.push((text("uv"), true.into()));
    }
    if !options.is_empty() {
        fields.push((7.into(), Value::Map(options.into_iter().collect())));
    }
    encode(MAKE_CREDENTIAL, Value::Map(fields.into_iter().collect()))
}

pub fn assertion(rp: &str, data: &[u8], handle: &[u8], flags: u8) -> Result<Vec<u8>, Error> {
    let descriptor = map([
        (text("type"), text("public-key")),
        (text("id"), Value::Bytes(handle.into())),
    ]);
    let mut opts = vec![(text("up"), (flags & PRESENCE != 0).into())];
    if flags & VERIFY != 0 {
        opts.push((text("uv"), true.into()));
    }
    encode(
        GET_ASSERTION,
        map([
            (1.into(), text(rp)),
            (2.into(), Value::Bytes(Sha256::digest(data).to_vec())),
            (3.into(), Value::Array(vec![descriptor])),
            (5.into(), Value::Map(opts.into_iter().collect())),
        ]),
    )
}

fn authenticator_data<'a>(response: &'a Value, rp: &str, required: u8) -> Result<&'a [u8], Error> {
    let data = bytes(entry(response, 2.into()))?;
    if data.len() < 37
        || data[..32] != Sha256::digest(rp.as_bytes())[..]
        || data[32] & required != required
    {
        return Err("authenticator data does not match the requested application or flags".into());
    }
    Ok(data)
}

pub struct Credential {
    pub public_key: Vec<u8>,
    pub handle: Vec<u8>,
    pub authdata: Vec<u8>,
    pub signature: Vec<u8>,
    pub certificate: Vec<u8>,
}

pub fn credential(response: &Value, rp: &str, flags: u8) -> Result<Credential, Error> {
    let data = authenticator_data(response, rp, 0x40 | PRESENCE | (flags & VERIFY))?;
    let len = data.get(53..55).ok_or("missing credential length")?;
    let end = 55 + u16::from_be_bytes([len[0], len[1]]) as usize;
    let handle = data
        .get(55..end)
        .filter(|b| !b.is_empty())
        .ok_or("invalid credential ID")?;
    let mut items = cbor::Deserializer::from_slice(&data[end..]).into_iter::<Value>();
    let key = items.next().ok_or("missing credential public key")??;
    if data[32] & 0x80 != 0 {
        items.next().ok_or("missing authenticator extensions")??;
    }
    if items.next().is_some() {
        return Err("trailing credential data".into());
    }
    // COSE EC2, ES256, P-256. OpenSSH expects an uncompressed SEC1 point.
    for (label, expected) in [(1, 2), (3, -7), (-1, 1)] {
        if entry(&key, label.into()) != Some(&expected.into()) {
            return Err("expected an ES256 credential".into());
        }
    }
    let mut public_key = vec![4];
    for label in [-2, -3] {
        let coord = bytes(entry(&key, label.into()))?;
        if coord.len() != 32 {
            return Err("invalid P-256 coordinate".into());
        }
        public_key.extend_from_slice(coord);
    }
    PublicKey::from_sec1_bytes(&public_key).map_err(|_| "invalid P-256 public key")?;
    let statement = entry(response, 3.into()).ok_or("missing attestation statement")?;
    let signature = entry(statement, text("sig"))
        .map(|v| bytes(Some(v)))
        .transpose()?
        .unwrap_or_default();
    let certificate = match entry(statement, text("x5c")) {
        Some(Value::Array(chain)) => bytes(chain.first())?,
        None => &[],
        _ => return Err("invalid attestation certificates".into()),
    };
    Ok(Credential {
        public_key,
        handle: handle.into(),
        signature: signature.into(),
        certificate: certificate.into(),
        authdata: cbor::to_vec(&Value::Bytes(data.into()))?,
    })
}

pub struct Signed {
    pub flags: u8,
    pub counter: u32,
    pub signature: Signature,
}

pub fn signed(response: &Value, rp: &str, flags: u8, handle: &[u8]) -> Result<Signed, Error> {
    if let Some(descriptor) = entry(response, 1.into()) {
        if bytes(entry(descriptor, text("id")))? != handle {
            return Err("unexpected signing credential".into());
        }
    }
    let data = authenticator_data(response, rp, flags & (PRESENCE | VERIFY))?;
    if data.len() != 37 || data[32] & 0xc0 != 0 {
        return Err("assertion contains data the SSH signature format cannot represent".into());
    }
    let signature = Signature::from_der(bytes(entry(response, 3.into()))?)
        .map_err(|_| "invalid ECDSA signature")?;
    Ok(Signed {
        flags: data[32],
        counter: u32::from_be_bytes(data[33..37].try_into()?),
        signature,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn android_enrollment_options_and_canonical_order() {
        for (flags, expected) in [
            (0, None),
            (RESIDENT, Some(map([(text("rk"), true.into())]))),
            (
                VERIFY | RESIDENT,
                Some(map([(text("rk"), true.into()), (text("uv"), true.into())])),
            ),
        ] {
            let request = enrollment("ssh:", b"challenge", "user", &[7; 32], flags).unwrap();
            assert_eq!(request[0], MAKE_CREDENTIAL);
            let body: Value = cbor::from_slice(&request[1..]).unwrap();
            assert_eq!(entry(&body, 7.into()), expected.as_ref());
            assert_eq!(
                bytes(entry(&body, 1.into())).unwrap(),
                &Sha256::digest(b"challenge")[..]
            );
            assert_eq!(
                entry(entry(&body, 2.into()).unwrap(), text("id")),
                Some(&text("ssh:"))
            );
            assert_eq!(cbor::to_vec(&body).unwrap(), request[1..]);
        }
    }

    #[test]
    fn mismatched_application_or_missing_verification_fails() {
        let mut data = Sha256::digest(b"ssh:").to_vec();
        data.extend([PRESENCE, 0, 0, 0, 7]);
        let response = map([(2.into(), Value::Bytes(data))]);
        assert!(authenticator_data(&response, "ssh:", PRESENCE).is_ok());
        assert!(authenticator_data(&response, "ssh:", VERIFY).is_err());
        assert!(authenticator_data(&response, "ssh:other", PRESENCE).is_err());
    }
}
