//! In-process fixed counterparts used by the compiled verification command.

use std::sync::Arc;

use rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer};
use tokio::{
    io::{self, AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt},
    net::TcpListener,
};
use tokio_rustls::TlsAcceptor;

pub const CA: &[u8] = include_bytes!("../../../hostserver/tests/data/client_tls/ca.der");
const CERT: &[u8] = include_bytes!("../../../hostserver/tests/data/client_tls/server.der");
const KEY: &[u8] = include_bytes!("../../../hostserver/tests/data/client_tls/server-key.der");

pub async fn run(listener: TcpListener, enhanced: bool) -> bool {
    let Ok((stream, _)) = listener.accept().await else {
        return false;
    };
    let result = if enhanced {
        let Ok(config) = rustls::ServerConfig::builder_with_provider(Arc::new(
            rustls::crypto::ring::default_provider(),
        ))
        .with_safe_default_protocol_versions() else {
            return false;
        };
        let Ok(config) = config.with_no_client_auth().with_single_cert(
            vec![CertificateDer::from(CERT)],
            PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(KEY)),
        ) else {
            return false;
        };
        let Ok(stream) = TlsAcceptor::from(Arc::new(config)).accept(stream).await else {
            return false;
        };
        counterpart(stream, true).await
    } else {
        counterpart(stream, false).await
    };
    result.is_ok()
}

async fn counterpart(
    mut stream: impl AsyncRead + AsyncWrite + Unpin,
    enhanced: bool,
) -> io::Result<()> {
    if enhanced {
        exchange(&mut stream, &[255, 253, 40], &[255, 251, 40]).await?;
        exchange(
            &mut stream,
            &[255, 250, 40, 8, 2, 255, 240],
            b"\xff\xfa\x28\x02\x07IBM-3278-2-E\xff\xf0",
        )
        .await?;
        exchange(
            &mut stream,
            b"\xff\xfa\x28\x02\x04IBM-3278-2-E\xff\xf0",
            &[255, 250, 40, 3, 7, 255, 240],
        )
        .await?;
        stream.write_all(&[255, 250, 40, 3, 4, 255, 240]).await?;
    } else {
        exchange(
            &mut stream,
            &[255, 253, 25, 255, 251, 25, 255, 253, 0, 255, 251, 0],
            &[255, 251, 25, 255, 253, 25, 255, 251, 0, 255, 253, 0],
        )
        .await?;
    }

    write_record(&mut stream, enhanced, &[0x11, 0, 0, 1, 0xff, 2]).await?;
    let query = read_record(&mut stream).await?;
    let payload = if enhanced {
        let Some((&[0, 0, 0, 0, 0], payload)) = query.split_first_chunk::<5>() else {
            return Err(invalid());
        };
        payload
    } else {
        &query
    };
    if payload.len() != 130 || payload.first() != Some(&0x88) {
        return Err(invalid());
    }
    write_record(&mut stream, enhanced, &[0xf5, 0xc2, 0x1d, 0xc0, 0x13, 0xc1]).await?;
    let expected = [0x7d, 0x40, 0xc3, 0x11, 0x40, 0xc1, 0xd6, 0xd2];
    let aid = read_record(&mut stream).await?;
    let header = if enhanced { &[0; 5][..] } else { &[][..] };
    if aid.strip_prefix(header) != Some(expected.as_slice()) {
        return Err(invalid());
    }
    write_record(&mut stream, enhanced, &[0xf1, 0xc2]).await?;
    if stream.read(&mut [0]).await? != 0 {
        return Err(invalid());
    }
    Ok(())
}

async fn exchange(
    stream: &mut (impl AsyncRead + AsyncWrite + Unpin),
    offer: &[u8],
    expected: &[u8],
) -> io::Result<()> {
    stream.write_all(offer).await?;
    stream.flush().await?;
    let mut response = vec![0; expected.len()];
    stream.read_exact(&mut response).await?;
    if response == expected {
        Ok(())
    } else {
        Err(invalid())
    }
}

async fn write_record(
    stream: &mut (impl AsyncWrite + Unpin),
    enhanced: bool,
    payload: &[u8],
) -> io::Result<()> {
    let mut wire = Vec::new();
    if enhanced {
        wire.extend([0; 5]);
    }
    for &byte in payload {
        wire.push(byte);
        if byte == 255 {
            wire.push(byte);
        }
    }
    wire.extend([255, 239]);
    stream.write_all(&wire).await?;
    stream.flush().await
}

async fn read_record(stream: &mut (impl AsyncRead + Unpin)) -> io::Result<Vec<u8>> {
    let mut record = Vec::new();
    for _ in 0..1024 {
        let byte = stream.read_u8().await?;
        if byte == 255 {
            match stream.read_u8().await? {
                239 => return Ok(record),
                255 => {}
                _ => return Err(invalid()),
            }
        }
        record.push(byte);
    }
    Err(invalid())
}

fn invalid() -> io::Error {
    io::ErrorKind::InvalidData.into()
}
