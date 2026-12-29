//! The connections to the clients.
//!
//! Each client has its own queue. Thus, a client that does not read its messages cannot stop the daemon.

use std::{collections::BTreeMap, sync::Arc, time::Duration};

use gsm_core::message::{DaemonMessage, Event, Reply, Request, decode, encode};
use gsm_os::local::{Connection, Listener, Receiver, Sender};
use tokio::{
    sync::mpsc,
    task::JoinSet,
    time::{sleep, timeout},
};

use crate::{daemon_log, manager::Input};

/// The maximum number of messages that wait for one client.
const QUEUE: usize = 2048;
/// A user has only a small number of clients. This limit stops a defect from using all memory.
const MAX_CLIENTS: usize = 64;
/// The time that a client has to read one message.
const SEND_LIMIT: Duration = Duration::from_secs(60);
/// The time between two attempts after an error of the operating system.
const RETRY: Duration = Duration::from_millis(200);

/// The number of a client in this daemon.
pub(crate) type ClientId = u64;
type Frame = Arc<[u8]>;

/// Sends messages to one client.
#[derive(Debug, Clone)]
pub(crate) struct Client(mpsc::Sender<Frame>);

impl Client {
    /// Sends the answer to a request.
    pub(crate) fn answer(&self, id: u32, answer: Result<Reply, String>) {
        let message = match answer {
            Ok(reply) => DaemonMessage::Reply { id, reply },
            Err(message) => DaemonMessage::Refusal { id, message },
        };
        let frame = encode(&message).or_else(|error| {
            let message = error.to_string();
            encode(&DaemonMessage::Refusal { id, message })
        });
        if let Ok(frame) = frame {
            // If the queue is full, the next event closes the connection.
            let _ = self.0.try_send(frame.into());
        }
    }
}

/// All clients that are connected now.
#[derive(Debug, Default)]
pub(crate) struct Clients(BTreeMap<ClientId, Client>);

impl Clients {
    /// Adds a client. If there are too many, the connection closes.
    pub(crate) fn add(&mut self, id: ClientId, client: Client) {
        if self.0.len() < MAX_CLIENTS {
            self.0.insert(id, client);
        } else {
            daemon_log::warn("a client could not connect, because there are too many clients");
        }
    }

    pub(crate) fn remove(&mut self, id: ClientId) {
        self.0.remove(&id);
    }

    pub(crate) fn get(&self, id: ClientId) -> Option<&Client> {
        self.0.get(&id)
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Sends an event to all clients.
    ///
    /// A client that is too slow loses lines of a log. If it would lose a different event, the connection closes,
    /// because the client would then show an incorrect state.
    pub(crate) fn send(&mut self, event: Event) {
        let is_optional = matches!(event, Event::LogLine { .. } | Event::Progress { .. });
        match encode(&DaemonMessage::Event(event)) {
            Ok(frame) => {
                let frame: Frame = frame.into();
                self.0.retain(|_, client| {
                    client.0.try_send(Arc::clone(&frame)).is_ok() || is_optional
                });
            }
            Err(error) => daemon_log::warn(&format!("an event was not sent: {error}")),
        }
    }
}

/// Accepts clients until `end` is complete. Then it waits until all clients got their last messages.
pub(crate) async fn accept(listener: Listener, inputs: mpsc::Sender<Input>, end: impl Future) {
    let mut tasks = JoinSet::new();
    let clients = async {
        let mut id = 0;
        loop {
            let connection = loop {
                match listener.accept().await {
                    Ok(connection) => break connection,
                    Err(error) => {
                        daemon_log::warn(&format!("a client could not connect: {error}"));
                        sleep(RETRY).await;
                    }
                }
            };
            // Remove the results of the clients that ended.
            while tasks.try_join_next().is_some() {}
            tasks.spawn(serve(id, connection, inputs.clone()));
            id += 1;
        }
    };
    tokio::select! {
        () = clients => {}
        _ = end => {}
    }
    // A client that connects from now on must start a new daemon.
    drop(listener);
    while tasks.join_next().await.is_some() {}
}

/// Carries the messages of one client until it closes the connection.
async fn serve(id: ClientId, connection: Connection, inputs: mpsc::Sender<Input>) {
    let (sender, frames) = mpsc::channel(QUEUE);
    let client = Client(sender);
    // The manager has the only other copy of `client`. If it drops the copy, the function `send` ends.
    let connected = Input::Connected {
        client: id,
        sender: client.clone(),
    };
    if inputs.send(connected).await.is_err() {
        // The daemon stops.
        return;
    }
    let requests = receive(id, connection.receiver, client, &inputs);
    tokio::select! {
        () = requests => {}
        () = send(connection.sender, frames) => {}
    }
    // After the end of the manager, nobody needs this message.
    let _ = inputs.send(Input::Disconnected { client: id }).await;
}

/// Reads the requests of a client.
async fn receive(
    id: ClientId,
    mut receiver: Receiver,
    client: Client,
    inputs: &mpsc::Sender<Input>,
) {
    // Only the manager keeps the client. Thus, it can close the connection.
    let weak = client.0.downgrade();
    drop(client);
    loop {
        // A client that ends at an incorrect moment is not a problem of the daemon.
        let Ok(Some(frame)) = receiver.receive().await else {
            return;
        };
        match decode::<Request>(&frame) {
            Ok(request) => {
                let request = Input::Request {
                    client: id,
                    request,
                };
                if inputs.send(request).await.is_err() {
                    // The daemon stops. The function `send` first sends the last messages.
                    return std::future::pending().await;
                }
            }
            Err(error) => {
                daemon_log::warn(&format!("a client sent an incorrect message: {error}"));
                if let Some(sender) = weak.upgrade() {
                    // No request has the number 0. A client of a different version sees the version in this message.
                    Client(sender).answer(0, Err(error.to_string()));
                }
            }
        }
    }
}

async fn send(mut sender: Sender, mut frames: mpsc::Receiver<Frame>) {
    while let Some(frame) = frames.recv().await {
        if !matches!(timeout(SEND_LIMIT, sender.send(&frame)).await, Ok(Ok(()))) {
            return;
        }
    }
}

#[cfg(test)]
mod tests {
    use gsm_core::text::LogLine;

    use super::*;

    fn removed() -> Event {
        Event::ServerRemoved {
            server: "a".to_owned().try_into().unwrap(),
        }
    }

    fn line() -> Event {
        Event::LogLine {
            server: "a".to_owned().try_into().unwrap(),
            line: LogLine::from("text".to_owned()),
        }
    }

    #[test]
    fn a_slow_client_loses_only_lines() {
        let mut clients = Clients::default();
        let (sender, mut frames) = mpsc::channel(2);
        clients.add(1, Client(sender));
        for _ in 0..5 {
            clients.send(line());
        }
        assert!(!clients.is_empty());
        assert!(frames.try_recv().is_ok());
        clients.send(removed());
        assert!(!clients.is_empty());
        // The queue is full again. The next important event closes the connection.
        clients.send(removed());
        assert!(clients.is_empty());
    }

    #[test]
    fn the_number_of_clients_has_a_limit() {
        let mut clients = Clients::default();
        for id in 0..100 {
            clients.add(id, Client(mpsc::channel(1).0));
        }
        assert_eq!(clients.0.len(), MAX_CLIENTS);
        assert!(clients.get(0).is_some());
        assert!(clients.get(99).is_none());
    }
}
