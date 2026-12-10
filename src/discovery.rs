use mdns_sd::{ServiceDaemon, ServiceEvent};
use std::{collections::BTreeMap, net::SocketAddrV4, time::Duration};

const SERVICE: &str = "_googlecast._tcp.local.";

#[derive(Clone, Debug)]
pub struct Receiver {
    pub id: String,
    pub name: String,
    pub address: SocketAddrV4,
}

pub async fn discover() -> Result<Vec<Receiver>, String> {
    let daemon = ServiceDaemon::new().map_err(|error| error.to_string())?;
    let result = collect(&daemon).await;
    let _ = daemon.shutdown();
    result
}

async fn collect(daemon: &ServiceDaemon) -> Result<Vec<Receiver>, String> {
    let events = daemon.browse(SERVICE).map_err(|error| error.to_string())?;
    let mut receivers = BTreeMap::new();
    let deadline = tokio::time::sleep(Duration::from_secs(3));
    tokio::pin!(deadline);
    loop {
        tokio::select! {
            _ = &mut deadline => break,
            event = events.recv_async() => match event.map_err(|error| error.to_string())? {
                ServiceEvent::ServiceResolved(service) => {
                    let Some(address) = service.get_addresses_v4().into_iter()
                        .filter(|address| !address.is_unspecified() && !address.is_multicast()
                            && !address.is_loopback() && !address.is_broadcast()).min()
                    else { continue };
                    // The Cast capability bitmask uses bit zero for video output.
                    let capabilities = service.get_property_val_str("ca").and_then(|value| value.parse::<u32>().ok());
                    if service.get_port() == 0 || capabilities.is_some_and(|value| value & 1 == 0) {
                        continue;
                    }
                    let name = service.get_property_val_str("fn")
                        .filter(|name| !name.is_empty()).unwrap_or(service.get_fullname());
                    receivers.insert(service.get_fullname().to_owned(), Receiver {
                        id: service.get_fullname().to_owned(),
                        name: name.to_owned(),
                        address: SocketAddrV4::new(address, service.get_port()),
                    });
                }
                ServiceEvent::ServiceRemoved(_, name) => { receivers.remove(&name); }
                _ => {}
            }
        }
    }
    let mut receivers: Vec<_> = receivers.into_values().collect();
    receivers.sort_by(|left, right| left.name.cmp(&right.name));
    Ok(receivers)
}
