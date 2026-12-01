// Software authenticator for the OpenSSH integration test, built only as an example.
use p256::ecdsa::{signature::Signer, Signature, SigningKey};
use serde_cbor_2::{self as cbor, Value};
use sha2::{Digest, Sha256};
use std::io::{self, Read, Write};

fn field(body: &Value, name: Value) -> &Value {
    let Value::Map(map) = body else {
        panic!("expected map")
    };
    &map[&name]
}

fn text(s: &str) -> Value {
    Value::Text(s.into())
}
fn map<const N: usize>(pairs: [(Value, Value); N]) -> Value {
    Value::Map(pairs.into_iter().collect())
}

fn main() {
    let mut input = Vec::new();
    io::stdin().read_to_end(&mut input).unwrap();
    let body: Value = cbor::from_slice(&input[1..]).unwrap();
    let key = SigningKey::from_slice(&[7; 32]).unwrap();
    let id = Value::Bytes(b"test-id".to_vec());
    let mut data = Sha256::digest(b"ssh:").to_vec();
    let reply = match input[0] {
        1 => {
            assert_eq!(field(field(&body, 2.into()), text("id")), &text("ssh:"));
            assert_eq!(
                field(&body, 7.into()),
                &map([(text("rk"), true.into()), (text("uv"), true.into())])
            );
            data.extend_from_slice(&[0x45, 0, 0, 0, 0]);
            data.extend_from_slice(&[0; 16]);
            data.extend_from_slice(b"\x00\x07test-id");
            let point = key.verifying_key().to_encoded_point(false);
            let public = map([
                (1.into(), 2.into()),
                (3.into(), (-7).into()),
                ((-1).into(), 1.into()),
                ((-2).into(), Value::Bytes(point.x().unwrap().to_vec())),
                ((-3).into(), Value::Bytes(point.y().unwrap().to_vec())),
            ]);
            cbor::to_writer(&mut data, &public).unwrap();
            map([
                (1.into(), text("none")),
                (2.into(), Value::Bytes(data)),
                (3.into(), map([])),
            ])
        }
        2 => {
            assert_eq!(field(&body, 1.into()), &text("ssh:"));
            let Value::Array(allowed) = field(&body, 3.into()) else {
                panic!("missing allowList")
            };
            assert_eq!(field(&allowed[0], text("id")), &id);
            assert_eq!(
                field(&body, 5.into()),
                &map([(text("up"), true.into()), (text("uv"), true.into())])
            );
            data.extend_from_slice(&[5, 0, 0, 0, 1]);
            let Value::Bytes(hash) = field(&body, 2.into()) else {
                panic!("missing hash")
            };
            let signed_data = [data.as_slice(), hash.as_slice()].concat();
            let signature: Signature = key.sign(&signed_data);
            map([
                (2.into(), Value::Bytes(data)),
                (3.into(), Value::Bytes(signature.to_der().as_bytes().into())),
            ])
        }
        _ => panic!("unexpected command"),
    };
    let mut out = io::stdout().lock();
    out.write_all(&[0]).unwrap();
    cbor::to_writer(out, &reply).unwrap();
}
