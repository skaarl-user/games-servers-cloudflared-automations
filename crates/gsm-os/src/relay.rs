//! The traffic between the players and a game server in isolation (ADR 0011).
//!
//! The game server accepts connections only from its own isolation. The daemon opens the port for the players.
//! The launcher keeps one connection to the daemon in reserve, and the daemon uses it for the next player:
//!
//! 1. The daemon sends [`START`].
//! 2. The launcher connects to the game server, and it answers with [`OPEN`] or [`CLOSED`].
//! 3. The two programs carry all bytes until one side closes. At the same time, the launcher makes a new reserve.
//!
//! A hacked game server can also connect to the daemon in place of the launcher.
//! It then gets only the traffic of its own players.

use std::{
    collections::HashMap,
    io,
    net::{IpAddr, Ipv4Addr, SocketAddr},
    path::{Path, PathBuf},
    pin::pin,
    sync::{Arc, Mutex, PoisonError},
    time::Duration,
};

use interprocess::local_socket::tokio::{Listener, Stream, prelude::*};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt, copy, sink},
    net::{TcpListener, TcpStream},
    time::{sleep, timeout},
};

use crate::channel;

const START: u8 = 1;
const OPEN: u8 = 1;
const CLOSED: u8 = 0;

/// The maximum time to connect a player to the game server.
const CONNECT_LIMIT: Duration = Duration::from_secs(10);
/// The time that a player has to read the last data after the game server closed the connection.
const LAST_DATA_LIMIT: Duration = Duration::from_secs(2);
/// The time between two attempts after an error of the operating system.
const RETRY: Duration = Duration::from_millis(200);

/// The maximum number of connections at the same time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    /// The maximum for all players. The default is 128.
    pub total: usize,
    /// The maximum for one address. The default is 8.
    ///
    /// This limit does not apply to this computer, because an add-on carries many players from here.
    pub per_address: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            total: 128,
            per_address: 8,
        }
    }
}

/// The daemon side of the relay to one game server.
#[derive(Debug, Clone)]
pub struct Relay(Arc<Listener>);

impl Relay {
    pub(crate) fn new(name: &Path, server: Option<&channel::Identity>) -> io::Result<Self> {
        Ok(Self(Arc::new(channel::listen(name, server)?)))
    }

    /// Examines if the game server accepts connections. The daemon uses it to find when the server is ready.
    pub async fn is_ready(&self) -> bool {
        self.connect().await.is_ok()
    }

    /// Carries the traffic of all players who connect to `players`.
    ///
    /// This function never ends. Stop it to close the port and all connections.
    pub async fn serve(&self, players: TcpListener, limits: Limits) {
        let connections = Arc::new(Connections::new(limits));
        let mut tasks = tokio::task::JoinSet::new();
        loop {
            // Remove the results of the tasks that ended.
            while tasks.try_join_next().is_some() {}
            let Ok((player, address)) = players.accept().await else {
                // For example, the process has too many open files. A different player can leave soon.
                sleep(RETRY).await;
                continue;
            };
            // Above the limit, the software closes the connection immediately.
            if let Some(place) = Connections::enter(&connections, address) {
                let relay = self.clone();
                tasks.spawn(async move {
                    let _place = place;
                    if let Ok(channel) = relay.connect().await {
                        carry(player, channel).await;
                    }
                });
            }
        }
    }

    /// Asks the launcher for a connection to the game server.
    async fn connect(&self) -> io::Result<Stream> {
        timeout(CONNECT_LIMIT, async {
            let mut channel = self.0.accept().await?;
            channel.write_all(&[START]).await?;
            match channel.read_u8().await? {
                OPEN => Ok(channel),
                _ => Err(io::ErrorKind::ConnectionRefused.into()),
            }
        })
        .await?
    }
}

/// The launcher side of the relay. It ends when the daemon does not listen.
pub(crate) async fn run_in_isolation(name: PathBuf, port: u16) -> io::Result<()> {
    loop {
        let mut channel = channel::connect(&name).await?;
        match channel.read_u8().await {
            Ok(START) => {
                tokio::spawn(async move {
                    let server = TcpStream::connect((Ipv4Addr::LOCALHOST, port)).await;
                    let answer = if server.is_ok() { OPEN } else { CLOSED };
                    if channel.write_all(&[answer]).await.is_ok()
                        && let Ok(server) = server
                    {
                        carry(server, channel).await;
                    }
                });
            }
            // The daemon closed this connection. If it stopped, the next connection fails.
            _ => sleep(RETRY).await,
        }
    }
}

/// Carries the bytes in the two directions until one side closes the connection.
///
/// A pipe on Windows cannot close only one direction. Thus, the end of one direction ends the two directions.
async fn carry(mut socket: TcpStream, channel: Stream) {
    // Without this option, the operating system collects small messages. This makes a game slow.
    let _ = socket.set_nodelay(true);
    let (mut from_socket, mut to_socket) = socket.split();
    let (mut from_channel, mut to_channel) = (&channel, &channel);
    {
        let mut answers = pin!(copy(&mut from_channel, &mut to_socket));
        tokio::select! {
            result = copy(&mut from_socket, &mut to_channel) => {
                if result.is_ok() {
                    return;
                }
                // The other side closed the channel. But its last message can still be there.
                let _ = timeout(LAST_DATA_LIMIT, answers).await;
            }
            _ = &mut answers => {}
        }
    }
    // If the software closes a socket with unread data, the other side can lose the last message.
    // An example is the reason why the game server removed the player.
    let _ = to_socket.shutdown().await;
    let _ = timeout(LAST_DATA_LIMIT, copy(&mut from_socket, &mut sink())).await;
}

/// The players who are connected now.
#[derive(Debug)]
struct Connections {
    limits: Limits,
    players: Mutex<HashMap<IpAddr, usize>>,
}

impl Connections {
    fn new(limits: Limits) -> Self {
        Self {
            limits,
            players: Mutex::default(),
        }
    }

    /// Reserves a place. The result is `None` if there are too many connections.
    fn enter(this: &Arc<Self>, address: SocketAddr) -> Option<Place> {
        // An IPv4 player can have an address such as `::ffff:192.0.2.1`.
        let address = address.ip().to_canonical();
        let mut players = this.players.lock().unwrap_or_else(PoisonError::into_inner);
        let total: usize = players.values().sum();
        let same = players.get(&address).copied().unwrap_or_default();
        let permitted =
            total < this.limits.total && (address.is_loopback() || same < this.limits.per_address);
        permitted.then(|| {
            players.insert(address, same + 1);
            Place {
                connections: Arc::clone(this),
                address,
            }
        })
    }
}

/// The place of one player. It becomes free when the software drops this value.
#[derive(Debug)]
struct Place {
    connections: Arc<Connections>,
    address: IpAddr,
}

impl Drop for Place {
    fn drop(&mut self) {
        let mut players = self
            .connections
            .players
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if let Some(count) = players.get_mut(&self.address) {
            *count -= 1;
            if *count == 0 {
                players.remove(&self.address);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn connections(total: usize, per_address: usize) -> Arc<Connections> {
        Arc::new(Connections::new(Limits { total, per_address }))
    }

    fn address(text: &str) -> SocketAddr {
        SocketAddr::new(text.parse().unwrap(), 1)
    }

    #[test]
    fn limits_the_connections_of_one_address() {
        let connections = connections(10, 2);
        let enter = |text| Connections::enter(&connections, address(text));
        let first = enter("192.0.2.1");
        let second = enter("::ffff:192.0.2.1");
        assert!(first.is_some() && second.is_some());
        assert!(enter("192.0.2.1").is_none());
        assert!(enter("192.0.2.2").is_some());
        drop(first);
        assert!(enter("192.0.2.1").is_some());
    }

    #[test]
    fn limits_all_connections_also_from_this_computer() {
        let connections = connections(3, 1);
        let enter = |text| Connections::enter(&connections, address(text));
        let places: Vec<_> = (0..3).filter_map(|_| enter("127.0.0.1")).collect();
        assert_eq!(places.len(), 3);
        assert!(enter("127.0.0.1").is_none());
        assert!(enter("192.0.2.1").is_none());
        drop(places);
        assert!(connections.players.lock().unwrap().is_empty());
        assert!(enter("192.0.2.1").is_some());
    }

    /// A relay without isolation. The isolation tests examine the full path.
    fn relay(root: &Path, port: u16) -> (Relay, tokio::task::JoinHandle<io::Result<()>>) {
        #[cfg(windows)]
        let name = {
            let _ = root;
            PathBuf::from(format!(r"\\.\pipe\gsm-test-{}", crate::unique::name()))
        };
        #[cfg(target_os = "linux")]
        let name = root.join("relay.sock");
        let relay = Relay::new(&name, None).unwrap();
        (relay, tokio::spawn(run_in_isolation(name, port)))
    }

    async fn serve(relay: &Relay, limits: Limits) -> SocketAddr {
        let players = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = players.local_addr().unwrap();
        let relay = relay.clone();
        tokio::spawn(async move { relay.serve(players, limits).await });
        address
    }

    #[tokio::test]
    async fn carries_the_traffic_of_many_players() {
        let root = tempfile::tempdir().unwrap();
        let server = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = server.local_addr().unwrap().port();
        let (relay, _launcher) = relay(root.path(), port);
        assert!(relay.is_ready().await);
        // The server sends all data back. After the byte 0, it says goodbye and ends the connection.
        tokio::spawn(async move {
            loop {
                let (mut player, _) = server.accept().await.unwrap();
                tokio::spawn(async move {
                    let mut data = [0; 1000];
                    while let Ok(1..) = player.read(&mut data[..1]).await {
                        let more = player.try_read(&mut data[1..]).unwrap_or_default();
                        let data = &data[..=more];
                        let end = data.iter().position(|byte| *byte == 0);
                        let answer = &data[..end.unwrap_or(data.len())];
                        player.write_all(answer).await.unwrap();
                        if end.is_some() {
                            player.write_all(b"goodbye").await.unwrap();
                            player.shutdown().await.unwrap();
                            let _ = copy(&mut player, &mut sink()).await;
                        }
                    }
                });
            }
        });
        let address = serve(&relay, Limits::default()).await;
        let mut tasks = tokio::task::JoinSet::new();
        for number in 1..=40_u8 {
            tasks.spawn(async move {
                let mut player = TcpStream::connect(address).await.unwrap();
                let data = vec![number; 50_000];
                let (mut reader, mut writer) = player.split();
                let mut answer = vec![0; data.len()];
                let (written, read) =
                    tokio::join!(writer.write_all(&data), reader.read_exact(&mut answer));
                written.unwrap();
                read.unwrap();
                assert!(answer == data);
                // The player continues to send. This must not delete the last message of the server.
                writer.write_all(&[0]).await.unwrap();
                for _ in 0..20 {
                    writer.write_all(&[1; 100]).await.unwrap();
                    sleep(Duration::from_millis(5)).await;
                }
                let mut last = Vec::new();
                reader.read_to_end(&mut last).await.unwrap();
                assert_eq!(last, b"goodbye");
            });
        }
        assert_eq!(tasks.join_all().await.len(), 40);
    }

    #[tokio::test]
    async fn the_server_sees_that_a_player_leaves() {
        let root = tempfile::tempdir().unwrap();
        let server = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = server.local_addr().unwrap().port();
        let (relay, _launcher) = relay(root.path(), port);
        let address = serve(&relay, Limits::default()).await;
        let mut player = TcpStream::connect(address).await.unwrap();
        player.write_all(b"hello").await.unwrap();
        let (mut connection, _) = server.accept().await.unwrap();
        let mut hello = [0; 5];
        connection.read_exact(&mut hello).await.unwrap();
        drop(player);
        let end = timeout(Duration::from_secs(5), connection.read(&mut hello)).await;
        assert!(matches!(end.unwrap(), Ok(0) | Err(_)));
    }

    #[tokio::test]
    async fn closes_a_player_above_the_limit() {
        let root = tempfile::tempdir().unwrap();
        let server = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = server.local_addr().unwrap().port();
        let (relay, _launcher) = relay(root.path(), port);
        let limits = Limits {
            total: 1,
            per_address: 1,
        };
        let address = serve(&relay, limits).await;
        let _first = TcpStream::connect(address).await.unwrap();
        let _connection = server.accept().await.unwrap();
        let mut second = TcpStream::connect(address).await.unwrap();
        assert!(matches!(second.read(&mut [0]).await, Ok(0) | Err(_)));
    }

    #[tokio::test]
    async fn a_stopped_server_is_not_ready() {
        let root = tempfile::tempdir().unwrap();
        let server = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = server.local_addr().unwrap().port();
        drop(server);
        let (relay, launcher) = relay(root.path(), port);
        assert!(!relay.is_ready().await);
        // The launcher stops its part when the daemon stops.
        drop(relay);
        let end = timeout(Duration::from_secs(5), launcher).await;
        assert!(end.unwrap().unwrap().is_err());
    }
}
