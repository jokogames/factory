//! Network layer: WebSocket (binary, postcard) on top of tokio.

use std::collections::HashMap;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use factory_shared::ids::SessionId;
use factory_shared::protocol::{self, ClientMsg, PROTOCOL_VERSION, ServerMsg, TICK_HZ};
use factory_shared::sync::lock;
use futures_util::{SinkExt, StreamExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{mpsc, watch};
use tokio_tungstenite::tungstenite::Message;

use crate::world::World;

#[derive(Clone, Debug)]
pub struct ServerConfig {
    pub bind: SocketAddr,
    pub world_name: String,
    /// World save file (no persistence if `None`).
    pub save_path: Option<PathBuf>,
    /// Answer LAN discovery queries.
    pub discoverable: bool,
}

type Outbox = mpsc::UnboundedSender<Vec<u8>>;

fn encode(msg: &ServerMsg) -> Option<Vec<u8>> {
    protocol::encode(msg).map_err(|e| log::error!("cannot encode {msg:?}: {e}")).ok()
}

fn send(tx: &Outbox, msg: &ServerMsg) {
    if let Some(bytes) = encode(msg) {
        let _ = tx.send(bytes);
    }
}

struct Shared {
    world: Mutex<World>,
    outboxes: Mutex<HashMap<SessionId, Outbox>>,
    save_path: Option<PathBuf>,
}

impl Shared {
    fn broadcast(&self, msg: &ServerMsg) {
        let Some(bytes) = encode(msg) else { return };
        for tx in lock(&self.outboxes).values() {
            let _ = tx.send(bytes.clone());
        }
    }

    fn save(&self) {
        if let Some(path) = &self.save_path {
            let mut w = lock(&self.world);
            if w.dirty
                && let Err(e) = w.save(path)
            {
                log::error!("World save failed: {e}");
            }
        }
    }
}

/// Server running on its own thread (embedded mode: solo / LAN host).
/// Dropping the handle stops it, which saves the world.
pub struct ServerHandle {
    pub addr: SocketAddr,
    shutdown: watch::Sender<bool>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl ServerHandle {
    pub fn stop(mut self) {
        self.stop_inner();
    }

    fn stop_inner(&mut self) {
        let _ = self.shutdown.send(true);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

impl Drop for ServerHandle {
    fn drop(&mut self) {
        self.stop_inner();
    }
}

pub fn start_in_background(config: ServerConfig) -> std::io::Result<ServerHandle> {
    // Bound synchronously so the caller knows the port right away, even when it
    // runs inside a tokio runtime itself.
    let std_listener = std::net::TcpListener::bind(config.bind)?;
    std_listener.set_nonblocking(true)?;
    let addr = std_listener.local_addr()?;
    // One thread is plenty for a handful of local players and spares the
    // memory of a worker pool on low-end phones.
    let rt = tokio::runtime::Builder::new_current_thread().enable_all().build()?;
    let (tx, rx) = watch::channel(false);
    let thread = std::thread::Builder::new().name("factory-server-main".into()).spawn(move || {
        rt.block_on(async move {
            match TcpListener::from_std(std_listener) {
                Ok(listener) => serve(listener, config, rx).await,
                Err(e) => log::error!("Server: {e}"),
            }
        });
        rt.shutdown_timeout(Duration::from_millis(500));
    })?;
    Ok(ServerHandle { addr, shutdown: tx, thread: Some(thread) })
}

/// Server main loop. Returns once `shutdown` becomes `true`.
pub async fn serve(listener: TcpListener, config: ServerConfig, mut shutdown: watch::Receiver<bool>) {
    let world = World::load_or_new(config.save_path.as_deref(), &config.world_name);
    let port = listener.local_addr().map(|a| a.port()).unwrap_or(0);
    let shared = Arc::new(Shared {
        world: Mutex::new(world),
        outboxes: Mutex::new(HashMap::new()),
        save_path: config.save_path.clone(),
    });
    shared.save();
    log::info!("Server listening on {:?}", listener.local_addr());

    let discovery = if config.discoverable {
        let s = shared.clone();
        crate::discovery::start_responder(port, move || {
            let w = lock(&s.world);
            (w.info.name.clone(), w.online_count() as u32)
        })
    } else {
        None
    };

    // Periodic state broadcast + save.
    let ticker = {
        let shared = shared.clone();
        tokio::spawn(async move {
            let mut tick = tokio::time::interval(Duration::from_millis(1000 / TICK_HZ as u64));
            let mut n: u64 = 0;
            loop {
                tick.tick().await;
                n += 1;
                let snap = lock(&shared.world).snapshot();
                if !snap.is_empty() {
                    shared.broadcast(&ServerMsg::Players(snap));
                }
                if n.is_multiple_of(TICK_HZ as u64 * 10) {
                    shared.save();
                }
            }
        })
    };

    loop {
        tokio::select! {
            res = listener.accept() => {
                match res {
                    Ok((stream, peer)) => {
                        let shared = shared.clone();
                        tokio::spawn(async move {
                            if let Err(e) = handle_client(stream, shared).await {
                                log::debug!("Client {peer}: {e}");
                            }
                        });
                    }
                    Err(e) => log::warn!("accept: {e}"),
                }
            }
            _ = shutdown.changed() => {
                if *shutdown.borrow() { break; }
            }
        }
    }
    ticker.abort();
    if let Some(d) = discovery {
        d.stop();
    }
    shared.save();
    log::info!("Server stopped");
}

async fn handle_client(stream: TcpStream, shared: Arc<Shared>) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let _ = stream.set_nodelay(true);
    let ws = tokio_tungstenite::accept_async(stream).await?;
    let (mut sink, mut stream) = ws.split();

    // 1. Handshake.
    let hello = tokio::time::timeout(Duration::from_secs(10), stream.next()).await?;
    let Some(Ok(Message::Binary(bytes))) = hello else {
        return Err("no Hello".into());
    };
    let Some(ClientMsg::Hello { version, secret, name }) = protocol::decode::<ClientMsg>(&bytes) else {
        return Err("invalid Hello".into());
    };
    if version != PROTOCOL_VERSION {
        let msg = ServerMsg::Rejected(format!(
            "Version incompatible (serveur {PROTOCOL_VERSION}, client {version}). Mets à jour l'application."
        ));
        if let Some(bytes) = encode(&msg) {
            sink.send(Message::Binary(bytes.into())).await?;
        }
        return Ok(());
    }

    let (tx, mut rx) = mpsc::unbounded_channel::<Vec<u8>>();
    let (join, info, monuments) = {
        let mut w = lock(&shared.world);
        let join = w.join(secret, &name);
        (join, w.info.clone(), w.monuments())
    };
    let session = join.session;
    {
        let mut outboxes = lock(&shared.outboxes);
        if let Some(old) = join.replaced {
            // Dropping its outbox closes the previous connection.
            outboxes.remove(&old);
        }
        outboxes.insert(session, tx.clone());
    }
    send(
        &tx,
        &ServerMsg::Welcome { world: info, session, you: join.player, pos: join.pos, first_visit: join.first_visit },
    );
    send(&tx, &ServerMsg::Monuments(monuments));
    if let Some(m) = join.new_monument {
        shared.broadcast(&ServerMsg::MonumentAdded(m));
    }
    log::info!("Session {session} opened ({name})");

    // 2. Writer: everything pushed to the outbox goes to the socket.
    let writer = tokio::spawn(async move {
        while let Some(bytes) = rx.recv().await {
            if sink.send(Message::Binary(bytes.into())).await.is_err() {
                break;
            }
        }
        let _ = sink.close().await;
    });

    // 3. Reader.
    while let Some(msg) = stream.next().await {
        let bytes = match msg {
            Ok(Message::Binary(b)) => b,
            Ok(Message::Close(_)) | Err(_) => break,
            Ok(_) => continue,
        };
        let Some(msg) = protocol::decode::<ClientMsg>(&bytes) else {
            continue;
        };
        match msg {
            ClientMsg::State { pos, heading } => {
                let mut w = lock(&shared.world);
                if !w.has_session(session) {
                    // Replaced by a newer connection.
                    break;
                }
                if !w.update_state(session, pos, heading)
                    && let Some(p) = w.session_pos(session)
                {
                    send(&tx, &ServerMsg::Correction { pos: p });
                }
            }
            ClientMsg::Ping(t) => {
                send(&tx, &ServerMsg::Pong(t));
            }
            ClientMsg::Hello { .. } => {}
        }
    }

    lock(&shared.world).leave(session);
    lock(&shared.outboxes).remove(&session);
    drop(tx);
    let _ = writer.await;
    log::info!("Session {session} closed");
    Ok(())
}
