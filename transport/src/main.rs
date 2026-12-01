use pxp::qr_code_device::{PxpQrCodeDevice, PxpTransports, QrCodeOperationHint};
use pxp::{PxpUpdate, UpdateSink};
use qrcode::{render::unicode::Dense1x2, EcLevel, QrCode};
use std::fs::OpenOptions;
use std::io::{self, Read, Write};
use std::time::Duration;

type Error = Box<dyn std::error::Error>;

struct Progress;
impl UpdateSink for Progress {
    fn send_update(&self, update: PxpUpdate) {
        if let PxpUpdate::Error(error) = update {
            eprintln!("ssh-phone: {error}");
        }
    }
}

async fn exchange(tunnel: &mut pxp::TunnelHandle, request: Vec<u8>) -> Result<Vec<u8>, Error> {
    tunnel.wait_for_connection().await?;
    tunnel
        .ctap_sender
        .send(request)
        .await
        .map_err(|_| "phone disconnected before request")?;
    let response = tunnel
        .ctap_receiver
        .recv()
        .await
        .ok_or("phone disconnected before response")?;
    Ok(response)
}

#[tokio::main]
async fn main() -> Result<(), Error> {
    // One raw CTAP command and response per process. EOF delimits each message.
    let mut request = Vec::new();
    io::stdin().take(65537).read_to_end(&mut request)?;
    if request.len() > 65536 {
        return Err("oversized CTAP request".into());
    }
    let hint = match request.first() {
        Some(1) => QrCodeOperationHint::MakeCredential,
        Some(2) => QrCodeOperationHint::GetAssertionRequest,
        _ => return Err("unsupported CTAP command".into()),
    };
    let device = PxpQrCodeDevice::new_transient(hint, PxpTransports::CloudAssistedOnly)?;
    let qr = QrCode::with_error_correction_level(device.qr_code.to_string(), EcLevel::L)?;
    let mut tty = OpenOptions::new().write(true).open("/dev/tty")
        .map_err(|e| format!("open /dev/tty: {e}; run SSH in a local interactive terminal to scan the phone QR code"))?;
    writeln!(
        tty,
        "Scan with your nearby phone:\n\x1b[30;107m{}\x1b[0m",
        qr.render::<Dense1x2>().build()
    )?;
    tty.flush()?;

    let mut tunnel = pxp::connect(device, Progress);
    let response = tokio::time::timeout(Duration::from_secs(180), exchange(&mut tunnel, request))
        .await
        .map_err(|_| "timed out waiting for the phone")??;
    if response.is_empty() || response.len() > 65536 {
        return Err("invalid CTAP response length".into());
    }
    {
        let mut out = io::stdout().lock();
        out.write_all(&response)?;
        out.flush()?;
    }
    // pxp bounds graceful shutdown to three seconds. A completed CTAP
    // response survives even if shutdown crosses the exchange deadline.
    tunnel.close().await;
    Ok(())
}
