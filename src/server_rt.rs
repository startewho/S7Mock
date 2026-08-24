//! Server runtime: owns a dedicated tokio runtime thread that runs the
//! `S7Server` accept/serve loop, plus the log channel drained by the UI.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::thread::JoinHandle;

use snap7_server::{CpuType, DataStore, FrameSink, FrameLog, S7Server, ServerConfig};

pub struct ServerRuntime {
    /// Shared data store — the UI writes into it directly while the server
    /// serves, so edits are immediately visible to connected clients.
    pub store: DataStore,
    running: Arc<AtomicBool>,
    stop_tx: Option<tokio::sync::oneshot::Sender<()>>,
    thread: Option<JoinHandle<()>>,
    log_rx: Receiver<FrameLog>,
    log_tx: mpsc::Sender<FrameLog>,
}

impl Default for ServerRuntime {
    fn default() -> Self {
        Self::new()
    }
}

impl ServerRuntime {
    pub fn new() -> Self {
        let (log_tx, log_rx) = mpsc::channel();
        let store = DataStore::new();
        // Register the DB area (size hint only; reads past written bytes -> 0).
        store.register_area(0x84, crate::model::DB_SIZE);
        Self {
            store,
            running: Arc::new(AtomicBool::new(false)),
            stop_tx: None,
            thread: None,
            log_rx,
            log_tx,
        }
    }

    pub fn is_running(&self) -> bool {
        self.running.load(Ordering::SeqCst)
    }

    /// Bind and serve on 127.0.0.1:`port` in a dedicated tokio thread.
    pub fn start(&mut self, port: u16) -> Result<(), String> {
        if self.is_running() {
            return Err("server already running".into());
        }
        let (stop_tx, stop_rx) = tokio::sync::oneshot::channel::<()>();
        let log_tx = self.log_tx.clone();
        let store = self.store.clone();
        let running = self.running.clone();
        running.store(true, Ordering::SeqCst);

        let handle = std::thread::spawn(move || {
            let rt = match tokio::runtime::Builder::new_multi_thread()
                .enable_all()
                .build()
            {
                Ok(rt) => rt,
                Err(e) => {
                    eprintln!("[s7mock] failed to start tokio runtime: {e}");
                    running.store(false, Ordering::SeqCst);
                    return;
                }
            };
            let result = rt.block_on(async move {
                let addr: std::net::SocketAddr = format!("127.0.0.1:{port}")
                    .parse()
                    .map_err(|e| e.to_string())?;
                let cfg = ServerConfig {
                    bind_addr: addr,
                    max_connections: 8,
                };
                let server = S7Server::bind(cfg).await.map_err(|e| e.to_string())?;
                let sink: Option<FrameSink> = Some(Arc::new(move |fl| {
                    let _ = log_tx.send(fl);
                }));
                let mut stop_rx = stop_rx;
                tokio::select! {
                    _ = &mut stop_rx => Ok(()),
                    r = server.serve_with_logger(store, sink) => {
                        r.map_err(|e| e.to_string())
                    }
                }
            });
            match result {
                Ok(()) => {}
                Err(msg) => eprintln!("[s7mock] server stopped: {msg}"),
            }
            rt.shutdown_timeout(std::time::Duration::from_millis(200));
            running.store(false, Ordering::SeqCst);
        });

        self.stop_tx = Some(stop_tx);
        self.thread = Some(handle);
        Ok(())
    }

    /// Stop the server and join the thread.
    pub fn stop(&mut self) {
        if let Some(tx) = self.stop_tx.take() {
            let _ = tx.send(());
        }
        if let Some(handle) = self.thread.take() {
            let _ = handle.join();
        }
        self.running.store(false, Ordering::SeqCst);
    }

    /// Drain all pending frame logs (call periodically from the UI thread).
    pub fn drain_logs(&mut self) -> Vec<FrameLog> {
        self.log_rx.try_iter().collect()
    }

    pub fn cpu_type(&self) -> CpuType {
        self.store.cpu_type()
    }

    pub fn set_cpu_type(&self, cpu: CpuType) {
        self.store.set_cpu_type(cpu);
    }
}

impl Drop for ServerRuntime {
    fn drop(&mut self) {
        self.stop();
    }
}