//! Android 2.26.43.72 EYi.A00, Ezv and Fbo.A00. Explicit one-shot UDP acquisition.
use super::{context, ntp};
use crate::{
    Error, Result,
    model::time::Timestamp,
    store::{ProtocolStore, Table},
    transport::abprops,
};
use std::{net::SocketAddr, time::Duration};
use tokio::{net::UdpSocket, time::timeout};

// EYi.A00 0120..0132, 0194..01e8. Era rollover is 2036-02-07.
const TIMEOUT: Duration = Duration::from_secs(20);
const ERA: i64 = 2_085_978_496_000;
const FIRST: i64 = -2_208_988_800_000;
const LAST: &[u8] = b"ntp-success-v1";
type Success = ([u8; 16], i64);

/// Result of explicit NTP acquisition. No timestamps or endpoint details.
#[derive(Debug, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SyncOutcome {
    /// A correlated reply passed admission and was saved.
    Updated,
    /// This process already synchronized within six hours.
    Recent,
}

fn encode(ms: i64) -> u64 {
    let delta = ms.wrapping_sub(if ms < ERA { FIRST } else { ERA }) as u64;
    ((delta / 1000) << 32) | (((delta % 1000) << 32) / 1000)
}
fn decode(raw: u64) -> i64 {
    // Fbo.A00 0000..006e rounds unsigned fractional seconds to milliseconds.
    let base = if raw >> 63 == 0 { ERA } else { FIRST };
    let fraction = ((raw & 0xffff_ffff) * 1000 + (1 << 31)) >> 32;
    base + (raw >> 32) as i64 * 1000 + fraction as i64
}
fn offset(sent: u64, bytes: &[u8], destination: i64) -> Option<i64> {
    // Ezv allocates 48 bytes. Connected UDP and a complete server header are
    // local checks. EYi.A00 022a..0252 compares all eight originate bytes.
    if bytes.len() < 48 || bytes[0] & 7 != 4 || bytes[0] >> 6 == 3 || !(1..=15).contains(&bytes[1])
    {
        return None;
    }
    let stamp =
        |i: usize| u64::from_be_bytes(bytes[i..i + 8].try_into().expect("complete NTP header"));
    if stamp(24) != sent {
        return None;
    }
    let (receive, transmit) = (stamp(32), stamp(40));
    // EYi.A00 0318..0408 and 8t2.A14 use signed subtraction and division.
    let a = decode(receive).wrapping_sub(decode(sent));
    let b = decode(transmit).wrapping_sub(destination);
    match (sent != 0 && receive != 0, transmit != 0) {
        (true, true) => Some(a.wrapping_add(b) / 2),
        (true, false) => Some(a),
        (false, true) => Some(b),
        _ => None,
    }
}

async fn query(addr: SocketAddr) -> Option<(i64, i64)> {
    let socket = UdpSocket::bind(if addr.is_ipv4() {
        "0.0.0.0:0"
    } else {
        "[::]:0"
    })
    .await
    .ok()?;
    socket.connect(addr).await.ok()?;
    let mut packet = [0; 48];
    packet[0] = 0x1b; // EYi.A00 013a..0160, version 3, client mode.
    let sent = encode(Timestamp::now().0);
    packet[40..].copy_from_slice(&sent.to_be_bytes());
    socket.send(&packet).await.ok()?;
    let n = socket.recv(&mut packet).await.ok()?;
    let destination = Timestamp::now().0;
    Some((offset(sent, &packet[..n], destination)?, destination))
}

fn recent(last: Option<Success>, now: Success) -> bool {
    // EYi.A00 0022..0064 uses elapsed time, independent of the cache age.
    last.is_some_and(|(epoch, t)| epoch == now.0 && t > 0 && t <= now.1 && now.1 - t < 21_600_000)
}
fn sample() -> Result<Success> {
    match context() {
        (Some(epoch), Some(elapsed)) => Ok((epoch, elapsed)),
        _ => Err(Error::invalid("clock", "elapsed realtime unavailable")),
    }
}
fn too_far(estimate: i64, wall: i64, server: i64) -> bool {
    // EYi.A00 040c..0488 rejects only when both clocks disagree by over a day.
    [wall, server]
        .iter()
        .all(|t| estimate.abs_diff(*t) > 86_400_000)
}

/// Resolve a caller-selected NTP host and synchronize the status clock.
/// UDP timestamps are unauthenticated. No WhatsApp connection is opened.
pub async fn sync_ntp(store: &ProtocolStore, host: &str) -> Result<SyncOutcome> {
    sync(store, host, 123).await
}

async fn sync(store: &ProtocolStore, host: &str, port: u16) -> Result<SyncOutcome> {
    sync_for(store, host, port, owner(store)?).await
}

pub(super) fn owner(store: &ProtocolStore) -> Result<[u8; 32]> {
    store.read(|tx| {
        crate::transport::account_authority::fingerprint(
            tx.generation(),
            crate::session::AccountRecord::load(tx)?.as_ref(),
        )
    })
}

pub(super) async fn sync_for(
    store: &ProtocolStore,
    host: &str,
    port: u16,
    expected: [u8; 32],
) -> Result<SyncOutcome> {
    if owner(store)? != expected {
        return Err(Error::invalid(
            "clock",
            "account changed before synchronization",
        ));
    }
    if store.read(|tx| Ok(recent(tx.get_json(Table::Checkpoints, LAST, 1)?, sample()?)))? {
        return Ok(SyncOutcome::Recent);
    }
    let addresses = timeout(TIMEOUT, tokio::net::lookup_host((host, port)))
        .await
        .ok()
        .and_then(|r| r.ok())
        .ok_or_else(|| Error::invalid("clock", "NTP resolution failed"))?;
    for addr in addresses {
        let Ok(Some((diff, destination))) = timeout(TIMEOUT, query(addr)).await else {
            continue;
        };
        return store.write(|tx| {
            if crate::transport::account_authority::fingerprint(
                tx.generation(),
                crate::session::AccountRecord::load_in_write(tx)?.as_ref(),
            )? != expected
            {
                return Err(Error::invalid(
                    "clock",
                    "account changed during synchronization",
                ));
            }
            let now = sample()?;
            if recent(tx.get_json(Table::Checkpoints, LAST, 1)?, now) {
                return Ok(SyncOutcome::Recent);
            }
            let wall = Timestamp::now().0;
            let server = super::a04_now_in_write(tx, wall)?;
            // EYi.A00 property 2225. Default to the bound if no settled value exists.
            if too_far(destination.wrapping_add(diff), wall, server)
                && abprops::property_value_in_write(tx, 2225)? != Some(0)
            {
                return Err(Error::invalid("clock", "NTP time outside clock bounds"));
            }
            ntp::save(tx, diff)?;
            tx.put_json(Table::Checkpoints, LAST, 1, &now)?;
            Ok(SyncOutcome::Updated)
        });
    }
    Err(Error::invalid("clock", "no usable NTP reply"))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ntp_era_correlation_rounding_and_guards() {
        assert_eq!(encode(0), 0x83aa7e8000000000);
        assert_eq!(encode(ERA), 0);
        for t in [0, 1, 999, ERA - 1, ERA, ERA + 1] {
            assert_eq!(decode(encode(t)), t)
        }
        let sent = encode(1000);
        let mut reply = [0; 48];
        reply[0] = 0x1c;
        reply[1] = 2;
        reply[24..32].copy_from_slice(&sent.to_be_bytes());
        reply[32..40].copy_from_slice(&encode(1002).to_be_bytes());
        reply[40..].copy_from_slice(&encode(1003).to_be_bytes());
        assert_eq!(offset(sent, &reply, 1010), Some(-2));
        assert_eq!(offset(sent + 1, &reply, 1010), None);
        assert_eq!(offset(sent, &reply[..47], 1010), None);
        reply[40..].fill(0);
        assert_eq!(offset(sent, &reply, 1010), Some(2));
        reply[32..].fill(0);
        assert_eq!(offset(sent, &reply, 1010), None);
        assert!(!too_far(86_400_000, 0, 0));
        assert!(!too_far(86_400_001, 0, 1));
        assert!(too_far(86_400_001, 0, 0));
        assert!(recent(Some(([0; 16], 1)), ([0; 16], 21_600_000)));
        assert!(!recent(Some(([0; 16], 1)), ([0; 16], 21_600_001)));
    }
    #[cfg(any(target_os = "linux", target_os = "android"))]
    #[tokio::test]
    async fn ntp_loopback_rejects_mismatch_then_persists_success() {
        let dir = tempfile::tempdir().unwrap();
        let store = super::super::tests::open(&dir);
        let socket = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let port = socket.local_addr().unwrap().port();
        for valid in [false, true] {
            let serve = async {
                let mut request = [0; 64];
                let (n, peer) = timeout(Duration::from_secs(5), socket.recv_from(&mut request))
                    .await
                    .unwrap()
                    .unwrap();
                assert_eq!(n, 48);
                assert_eq!(request[0], 0x1b);
                assert_eq!(request[1..40], [0; 39]);
                let mut response = [0; 48];
                response[0] = 0x1c;
                response[1] = 2;
                for chunk in response[24..].as_chunks_mut::<8>().0 {
                    chunk.copy_from_slice(&request[40..48]);
                }
                if !valid {
                    response[31] ^= 1
                }
                socket.send_to(&response, peer).await.unwrap();
            };
            let (result, ()) = tokio::join!(sync(&store, "127.0.0.1", port), serve);
            if valid {
                assert_eq!(result.unwrap(), SyncOutcome::Updated)
            } else {
                assert!(result.is_err())
            }
            assert_eq!(
                super::super::inspect(&store).unwrap().status_ntp_active,
                valid
            );
        }
        drop(store);
        let store = super::super::tests::open(&dir);
        assert_eq!(
            sync(&store, "127.0.0.1", port).await.unwrap(),
            SyncOutcome::Recent
        );
    }
    #[cfg(any(target_os = "linux", target_os = "android"))]
    #[tokio::test]
    async fn ntp_replacement_while_waiting_does_not_adopt_reply() {
        let dir = tempfile::tempdir().unwrap();
        let store = super::super::tests::open(&dir);
        let socket = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let port = socket.local_addr().unwrap().port();
        let previous = owner(&store).unwrap();
        let serve = async {
            let mut request = [0; 48];
            let (_, peer) = timeout(Duration::from_secs(5), socket.recv_from(&mut request))
                .await
                .unwrap()
                .unwrap();
            store
                .write(|tx| crate::session::AccountRecord::default().save(tx))
                .unwrap();
            let mut reply = [0; 48];
            reply[0] = 0x1c;
            reply[1] = 2;
            for stamp in reply[24..].as_chunks_mut::<8>().0 {
                stamp.copy_from_slice(&request[40..]);
            }
            socket.send_to(&reply, peer).await.unwrap();
        };
        let (result, ()) = tokio::join!(sync_for(&store, "127.0.0.1", port, previous), serve);
        assert!(
            result
                .unwrap_err()
                .to_string()
                .contains("account changed during synchronization")
        );
        assert!(!super::super::inspect(&store).unwrap().status_ntp_active);
        assert!(
            store
                .read(|tx| tx.get(Table::Checkpoints, LAST, 1))
                .unwrap()
                .is_none()
        );
    }
}
