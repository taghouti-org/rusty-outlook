//! Opt-in, local, single-account Model Context Protocol server.
mod tools;
pub use tools::{Call, Query, Source};

use crate::service::Request;
use crate::session::{save_json, Settings};
use anyhow::{ensure, Context, Result};
use axum::{
    extract::{Request as HttpRequest, State},
    http::{header, StatusCode},
    middleware::{from_fn_with_state, Next},
    response::{IntoResponse, Response},
    Router,
};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use rmcp::transport::streamable_http_server::{
    session::local::LocalSessionManager, StreamableHttpServerConfig, StreamableHttpService,
};
use serde::{Deserialize, Serialize};
use std::future::IntoFuture;
use std::net::{Ipv4Addr, TcpListener};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    mpsc, Arc,
};
use std::thread::JoinHandle;
use subtle::ConstantTimeEq;
use tokio::sync::oneshot;

const PORT: u16 = if cfg!(test) { 0 } else { 40616 };

pub(crate) fn secret() -> Result<String> {
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes).map_err(|_| anyhow::anyhow!("Could not generate an MCP token."))?;
    Ok(URL_SAFE_NO_PAD.encode(bytes))
}

#[derive(Deserialize, Serialize)]
struct Access {
    account: String,
    token: String,
    open_unread: bool,
}

pub struct Server {
    pub port: u16,
    access: Access,
    open_unread: Arc<AtomicBool>,
    stop: Option<oneshot::Sender<()>>,
    thread: Option<JoinHandle<()>>,
}

impl Drop for Server {
    fn drop(&mut self) {
        self.open_unread.store(false, Ordering::Release);
        if let Some(stop) = self.stop.take() {
            let _ = stop.send(());
        }
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

async fn require_token(
    State(expected): State<Arc<String>>,
    req: HttpRequest,
    next: Next,
) -> Response {
    let headers = req.headers();
    if headers.contains_key(header::ORIGIN) || headers.get_all(header::HOST).iter().count() != 1 {
        return StatusCode::FORBIDDEN.into_response();
    }
    let mut fields = headers.get_all(header::AUTHORIZATION).iter();
    if fields
        .next()
        .is_none_or(|value| !bool::from(value.as_bytes().ct_eq(expected.as_bytes())))
        || fields.next().is_some()
    {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let mut response = next.run(req).await;
    response.headers_mut().insert(
        header::CACHE_CONTROL,
        header::HeaderValue::from_static("no-store"),
    );
    response
}

impl Server {
    pub fn enable(settings: &Settings, commands: mpsc::Sender<Request>) -> Result<Self> {
        let access = Access {
            account: settings.name.clone(),
            token: secret()?,
            open_unread: false,
        };
        let server = Self::start(access, commands, PORT)?;
        server.save(settings)?;
        Ok(server)
    }

    pub fn restore(settings: &Settings, commands: mpsc::Sender<Request>) -> Result<Option<Self>> {
        let Some(dir) = settings.local_dir() else {
            return Ok(None);
        };
        let path = dir.join("mcp.json");
        if !path.try_exists()? {
            return Ok(None);
        }
        let access: Access = serde_json::from_slice(&std::fs::read(path)?)?;
        ensure!(
            access.account == settings.name,
            "MCP is disabled because the signed-in account changed."
        );
        Self::start(access, commands, PORT).map(Some)
    }

    pub fn disable(settings: &Settings) -> Result<()> {
        if let Some(dir) = settings.local_dir() {
            let path = dir.join("mcp.json");
            if path.try_exists()? {
                std::fs::remove_file(path)?;
            }
        }
        Ok(())
    }

    fn save(&self, settings: &Settings) -> Result<()> {
        if let Some(dir) = settings.local_dir() {
            save_json(&dir.join("mcp.json"), &self.access)?;
        }
        Ok(())
    }

    pub fn token(&self) -> &str {
        &self.access.token
    }
    pub fn open_unread(&self) -> bool {
        self.access.open_unread
    }

    pub fn set_unread(&mut self, settings: &Settings, enabled: bool) -> Result<()> {
        self.access.open_unread = enabled;
        if let Err(error) = self.save(settings) {
            self.access.open_unread = !enabled;
            return Err(error);
        }
        self.open_unread.store(enabled, Ordering::Release);
        Ok(())
    }

    fn start(access: Access, commands: mpsc::Sender<Request>, port: u16) -> Result<Self> {
        ensure!(
            URL_SAFE_NO_PAD
                .decode(&access.token)
                .is_ok_and(|bytes| bytes.len() == 32),
            "Invalid MCP token. Turn MCP off and on again."
        );
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, port))
            .context("MCP could not start. Check whether another account is using port 40616.")?;
        let port = listener.local_addr()?.port();
        listener.set_nonblocking(true)?;
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()?;
        let open_unread = Arc::new(AtomicBool::new(access.open_unread));
        let tools = tools::Mailbox::new(commands, open_unread.clone());
        let config = StreamableHttpServerConfig::default()
            .with_allowed_hosts([format!("127.0.0.1:{port}"), format!("localhost:{port}")])
            .enforce_origin_validation()
            .with_legacy_session_mode(false)
            .with_json_response(true)
            .with_max_request_body_bytes(64 * 1024);
        let service: StreamableHttpService<tools::Mailbox, LocalSessionManager> =
            StreamableHttpService::new(move || Ok(tools.clone()), Default::default(), config);
        let auth = Arc::new(format!("Bearer {}", access.token));
        let router = Router::new()
            .nest_service("/mcp", service)
            .layer(from_fn_with_state(auth, require_token));
        let (stop, shutdown) = oneshot::channel();
        let listener = {
            let _guard = runtime.enter();
            tokio::net::TcpListener::from_std(listener)?
        };
        let thread = std::thread::Builder::new()
            .name("outlook-mcp".into())
            .spawn(move || {
                runtime.block_on(async move {
                    // Dropping the runtime also closes keep-alive connections on revocation.
                    tokio::select! {
                        _=shutdown=>(),
                        _=axum::serve(listener,router).into_future()=>(),
                    }
                });
            })?;
        Ok(Self {
            port,
            access,
            open_unread,
            stop: Some(stop),
            thread: Some(thread),
        })
    }
}

#[cfg(test)]
pub(crate) mod tests;
