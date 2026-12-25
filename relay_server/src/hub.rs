//! In-memory routing state: who is connected, who watches whom, open rooms.

use std::collections::{HashMap, HashSet};
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

use tokio::sync::mpsc;
use toss_relay_protocol::{DeviceId, RoomError, ServerMessage};

/// Rooms outlive the client's own pairing timeout slightly.
const ROOM_LIFETIME: Duration = Duration::from_secs(330);

pub type Outbound = mpsc::Sender<ServerMessage>;
/// Unique per connection, so an old connection cannot clean up a newer one.
pub type ConnectionId = u64;

struct Client {
    connection: ConnectionId,
    outbound: Outbound,
    watching: HashSet<DeviceId>,
}

struct Room {
    owner: DeviceId,
    guest: Option<DeviceId>,
    expires: Instant,
}

#[derive(Default)]
struct State {
    next_connection: ConnectionId,
    clients: HashMap<DeviceId, Client>,
    rooms: HashMap<String, Room>,
}

pub struct Hub {
    max_clients: usize,
    state: Mutex<State>,
}

impl State {
    /// Two devices see each other only if both are online and both opted in.
    fn linked(&self, a: DeviceId, b: DeviceId) -> bool {
        let watches = |x: &DeviceId, y: &DeviceId| {
            self.clients.get(x).is_some_and(|c| c.watching.contains(y))
        };
        watches(&a, &b) && watches(&b, &a)
    }

    /// Never blocks. A client that cannot take a control message is stuck and
    /// will be dropped by its writer timeout.
    fn notify(&self, device: DeviceId, message: ServerMessage) {
        if let Some(client) = self.clients.get(&device) {
            let _ = client.outbound.try_send(message);
        }
    }

    fn announce(&self, a: DeviceId, b: DeviceId, online: bool) {
        self.notify(a, ServerMessage::Presence { device: b, online });
        self.notify(b, ServerMessage::Presence { device: a, online });
    }

    fn set_watching(&mut self, device: DeviceId, peers: HashSet<DeviceId>) {
        let Some(client) = self.clients.get(&device) else {
            return;
        };
        let affected: Vec<_> = client.watching.union(&peers).copied().collect();
        let before: Vec<_> = affected.iter().map(|p| self.linked(device, *p)).collect();
        if let Some(client) = self.clients.get_mut(&device) {
            client.watching = peers;
        }
        for (peer, was_linked) in affected.into_iter().zip(before) {
            let linked = self.linked(device, peer);
            if linked != was_linked {
                self.announce(device, peer, linked);
            }
        }
    }

    fn leave_rooms(&mut self, device: DeviceId) {
        let mut abandoned = Vec::new();
        self.rooms.retain(|_, room| {
            if room.owner == device {
                abandoned.extend(room.guest);
                return false;
            }
            if room.guest == Some(device) {
                room.guest = None;
                abandoned.push(room.owner);
            }
            true
        });
        for other in abandoned {
            self.notify(other, ServerMessage::RoomPeerLeft);
        }
    }

    fn remove(&mut self, device: DeviceId) {
        self.set_watching(device, HashSet::new());
        self.leave_rooms(device);
        self.clients.remove(&device);
    }
}

impl Hub {
    pub fn new(max_clients: usize) -> Self {
        Self {
            max_clients,
            state: Mutex::default(),
        }
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().expect("hub lock")
    }

    /// Registers a device. A newer connection replaces an older one, whose
    /// outbound channel then closes and ends it.
    pub fn connect(&self, device: DeviceId, outbound: Outbound) -> Option<ConnectionId> {
        let mut state = self.state();
        state.remove(device);
        if state.clients.len() >= self.max_clients {
            return None;
        }
        state.next_connection += 1;
        let connection = state.next_connection;
        state.clients.insert(
            device,
            Client {
                connection,
                outbound,
                watching: HashSet::new(),
            },
        );
        Some(connection)
    }

    pub fn disconnect(&self, device: DeviceId, connection: ConnectionId) {
        let mut state = self.state();
        if state
            .clients
            .get(&device)
            .is_some_and(|c| c.connection == connection)
        {
            state.remove(device);
        }
    }

    pub fn watch(&self, device: DeviceId, peers: HashSet<DeviceId>) {
        self.state().set_watching(device, peers);
    }

    /// Channel to a peer, if the two devices are linked.
    pub fn route(&self, from: DeviceId, to: DeviceId) -> Option<Outbound> {
        let state = self.state();
        if !state.linked(from, to) {
            return None;
        }
        state.clients.get(&to).map(|c| c.outbound.clone())
    }

    pub fn open_room(&self, device: DeviceId, name: String) -> Result<(), RoomError> {
        let mut state = self.state();
        state.leave_rooms(device);
        let now = Instant::now();
        state.rooms.retain(|_, room| room.expires > now);
        if state.rooms.contains_key(&name) {
            return Err(RoomError::Busy);
        }
        state.rooms.insert(
            name,
            Room {
                owner: device,
                guest: None,
                expires: now + ROOM_LIFETIME,
            },
        );
        Ok(())
    }

    /// On success both sides are told that the room is complete.
    pub fn join_room(&self, device: DeviceId, name: &str) -> Result<(), RoomError> {
        let mut state = self.state();
        state.leave_rooms(device);
        let room = state
            .rooms
            .get_mut(name)
            .filter(|room| room.expires > Instant::now() && room.owner != device)
            .ok_or(RoomError::NotFound)?;
        if room.guest.is_some() {
            return Err(RoomError::Busy);
        }
        room.guest = Some(device);
        let owner = room.owner;
        state.notify(owner, ServerMessage::RoomJoined);
        state.notify(device, ServerMessage::RoomJoined);
        Ok(())
    }

    pub fn leave_room(&self, device: DeviceId) {
        self.state().leave_rooms(device);
    }

    /// Channel to the other side of the room this device is in.
    pub fn room_peer(&self, device: DeviceId) -> Option<Outbound> {
        let state = self.state();
        let peer = state.rooms.values().find_map(|room| {
            if room.owner == device {
                room.guest
            } else if room.guest == Some(device) {
                Some(room.owner)
            } else {
                None
            }
        })?;
        state.clients.get(&peer).map(|c| c.outbound.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id(n: u8) -> DeviceId {
        DeviceId::from_keys(&[n; 32], &[n; 32])
    }

    fn join(hub: &Hub, n: u8) -> (ConnectionId, mpsc::Receiver<ServerMessage>) {
        let (tx, rx) = mpsc::channel(8);
        (hub.connect(id(n), tx).unwrap(), rx)
    }

    fn presence(n: u8, online: bool) -> ServerMessage {
        ServerMessage::Presence {
            device: id(n),
            online,
        }
    }

    #[test]
    fn routing_needs_mutual_watch() {
        let hub = Hub::new(10);
        let (_, mut a) = join(&hub, 1);
        let (_, mut b) = join(&hub, 2);

        hub.watch(id(1), [id(2)].into());
        assert!(hub.route(id(1), id(2)).is_none());
        assert!(a.try_recv().is_err(), "one-sided watch must leak nothing");

        hub.watch(id(2), [id(1)].into());
        assert!(hub.route(id(1), id(2)).is_some());
        assert_eq!(a.try_recv().unwrap(), presence(2, true));
        assert_eq!(b.try_recv().unwrap(), presence(1, true));

        hub.watch(id(2), HashSet::new());
        assert_eq!(a.try_recv().unwrap(), presence(2, false));
        assert!(hub.route(id(1), id(2)).is_none());
    }

    #[test]
    fn reconnect_replaces_and_survives_old_cleanup() {
        let hub = Hub::new(10);
        let (old, _rx) = join(&hub, 1);
        let (_, mut b) = join(&hub, 2);
        hub.watch(id(1), [id(2)].into());
        hub.watch(id(2), [id(1)].into());
        assert_eq!(b.try_recv().unwrap(), presence(1, true));

        let (_, _new) = join(&hub, 1);
        assert_eq!(b.try_recv().unwrap(), presence(1, false));
        hub.watch(id(1), [id(2)].into());
        assert_eq!(b.try_recv().unwrap(), presence(1, true));

        hub.disconnect(id(1), old);
        assert!(hub.route(id(2), id(1)).is_some());
    }

    #[test]
    fn rooms_take_one_guest_and_reset() {
        let hub = Hub::new(10);
        let (_, mut owner) = join(&hub, 1);
        let (guest_connection, _guest) = join(&hub, 2);
        let (_, _other) = join(&hub, 3);

        assert_eq!(hub.join_room(id(2), "AAAA"), Err(RoomError::NotFound));
        hub.open_room(id(1), "AAAA".into()).unwrap();
        assert_eq!(hub.open_room(id(3), "AAAA".into()), Err(RoomError::Busy));
        hub.join_room(id(2), "AAAA").unwrap();
        assert_eq!(owner.try_recv().unwrap(), ServerMessage::RoomJoined);
        assert_eq!(hub.join_room(id(3), "AAAA"), Err(RoomError::Busy));
        assert!(hub.room_peer(id(1)).is_some());

        hub.disconnect(id(2), guest_connection);
        assert_eq!(owner.try_recv().unwrap(), ServerMessage::RoomPeerLeft);
        hub.join_room(id(3), "AAAA").unwrap();
    }

    #[test]
    fn capacity_is_enforced() {
        let hub = Hub::new(1);
        let (_, _a) = join(&hub, 1);
        let (tx, _rx) = mpsc::channel(1);
        assert!(hub.connect(id(2), tx).is_none());
    }
}
