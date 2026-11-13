//! Servidor HTTP local (solo 127.0.0.1) del MCP. Cada sesión entra con su token.
use std::collections::HashMap;
use std::io::{Cursor, Read};
use std::sync::{Arc, Mutex};

use orchestator_core::CoreResult;
use orchestator_core::domain::SessionId;
use orchestator_core::ports::{AgentCaller, ToolGrant, ToolServer};
use orchestator_core::services::TrackerService;
use serde_json::{Value, json};
use tiny_http::{Header, Method, Request, Response, Server};

use crate::protocol::{self, Reply};

pub const SERVER_NAME: &str = "orchestator";
pub const MAX_BODY: usize = 1024 * 1024;

type Tokens = Mutex<HashMap<String, AgentCaller>>;

pub struct McpServer {
    port: u16,
    tokens: Arc<Tokens>,
    http: Arc<Server>,
}

impl McpServer {
    /// Escucha en `127.0.0.1:<puerto libre>` desde el hilo `mcp-server`.
    pub fn start(tracker: Arc<TrackerService>) -> std::io::Result<Arc<Self>> {
        let http = Server::http("127.0.0.1:0").map_err(std::io::Error::other)?;
        let port = http
            .server_addr()
            .to_ip()
            .map(|a| a.port())
            .ok_or_else(|| std::io::Error::other("el servidor MCP no tiene puerto TCP"))?;
        let http = Arc::new(http);
        let tokens: Arc<Tokens> = Arc::default();
        {
            let http = http.clone();
            let tokens = tokens.clone();
            std::thread::Builder::new()
                .name("mcp-server".into())
                .spawn(move || {
                    for request in http.incoming_requests() {
                        serve(request, port, &tokens, &tracker);
                    }
                })?;
        }
        Ok(Arc::new(Self { port, tokens, http }))
    }

    pub fn port(&self) -> u16 {
        self.port
    }
}

impl Drop for McpServer {
    fn drop(&mut self) {
        // Termina el bucle de `incoming_requests` del hilo.
        self.http.unblock();
    }
}

impl ToolServer for McpServer {
    fn grant(&self, caller: AgentCaller) -> CoreResult<ToolGrant> {
        let token = uuid::Uuid::new_v4().simple().to_string();
        self.tokens.lock().unwrap().insert(token.clone(), caller);
        Ok(ToolGrant {
            name: SERVER_NAME.into(),
            url: format!("http://127.0.0.1:{}/mcp", self.port),
            token,
        })
    }

    fn revoke(&self, session_id: &SessionId) {
        self.tokens
            .lock()
            .unwrap()
            .retain(|_, c| c.session_id != *session_id);
    }
}

/// Resultado de mirar ruta, método, origen, token y tamaño, sin leer el cuerpo.
#[derive(Debug, PartialEq)]
enum Gate {
    Pass(AgentCaller),
    Reject(u16, &'static str),
}

fn gate(
    method: &Method,
    url: &str,
    origin: Option<&str>,
    auth: Option<&str>,
    body_len: Option<usize>,
    port: u16,
    tokens: &Tokens,
) -> Gate {
    let path = url.split('?').next().unwrap_or_default();
    if path != "/mcp" {
        return Gate::Reject(404, "no encontrado");
    }
    if *method != Method::Post {
        return Gate::Reject(405, "método no permitido");
    }
    if let Some(o) = origin
        && o != format!("http://127.0.0.1:{port}")
        && o != format!("http://localhost:{port}")
    {
        return Gate::Reject(403, "origen no permitido");
    }
    let token = auth.and_then(|a| a.strip_prefix("Bearer ")).map(str::trim);
    let Some(caller) = token.and_then(|t| tokens.lock().unwrap().get(t).cloned()) else {
        return Gate::Reject(401, "token inválido");
    };
    if body_len.is_some_and(|n| n > MAX_BODY) {
        return Gate::Reject(413, "cuerpo demasiado grande");
    }
    Gate::Pass(caller)
}

fn json_response(status: u16, body: &Value) -> Response<Cursor<Vec<u8>>> {
    Response::from_data(body.to_string().into_bytes())
        .with_status_code(status)
        .with_header(
            Header::from_bytes(&b"Content-Type"[..], &b"application/json"[..])
                .expect("cabecera válida"),
        )
}

fn reject(status: u16, message: &str) -> Response<Cursor<Vec<u8>>> {
    json_response(status, &json!({ "error": message }))
}

fn serve(mut request: Request, port: u16, tokens: &Tokens, tracker: &TrackerService) {
    // `HeaderField::equiv` solo acepta `&'static str`.
    let header = |name: &'static str| {
        request
            .headers()
            .iter()
            .find(|h| h.field.equiv(name))
            .map(|h| h.value.as_str().to_string())
    };
    let (origin, auth) = (header("Origin"), header("Authorization"));
    let checked = gate(
        request.method(),
        request.url(),
        origin.as_deref(),
        auth.as_deref(),
        request.body_length(),
        port,
        tokens,
    );
    let response = match checked {
        Gate::Reject(status, message) => reject(status, message),
        Gate::Pass(caller) => {
            let mut body = Vec::new();
            match request
                .as_reader()
                .take(MAX_BODY as u64 + 1)
                .read_to_end(&mut body)
            {
                Err(_) => reject(400, "no se pudo leer el cuerpo"),
                Ok(_) if body.len() > MAX_BODY => reject(413, "cuerpo demasiado grande"),
                Ok(_) => match protocol::handle(&body, &caller, tracker) {
                    Reply::Json(v) => json_response(200, &v),
                    Reply::Accepted => Response::from_data(Vec::new()).with_status_code(202),
                },
            }
        }
    };
    if let Err(e) = request.respond(response) {
        eprintln!("mcp: no se pudo responder: {e}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use orchestator_core::testing::tracker_fx;
    use std::io::Write;
    use std::net::TcpStream;
    use std::time::Duration;

    const INIT: &str = r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18"}}"#;

    /// Petición HTTP/1.1 cruda; devuelve (estado, cuerpo).
    fn http(
        port: u16,
        method: &str,
        path: &str,
        headers: &[(&str, &str)],
        body: &str,
    ) -> (u16, String) {
        let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
        s.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        let mut req = format!(
            "{method} {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\
             Content-Type: application/json\r\nContent-Length: {}\r\n",
            body.len()
        );
        for (k, v) in headers {
            req.push_str(&format!("{k}: {v}\r\n"));
        }
        req.push_str("\r\n");
        req.push_str(body);
        s.write_all(req.as_bytes()).unwrap();
        let mut out = String::new();
        s.read_to_string(&mut out).unwrap();
        let status = out.split_whitespace().nth(1).unwrap().parse().unwrap();
        let body = out
            .split_once("\r\n\r\n")
            .map(|(_, b)| b.to_string())
            .unwrap_or_default();
        (status, body)
    }

    #[test]
    fn a_granted_token_reaches_the_tracker_until_revoked() {
        let f = tracker_fx();
        let server = McpServer::start(f.tracker.clone()).unwrap();
        let grant = server.grant(f.caller.clone()).unwrap();
        assert_eq!(grant.name, "orchestator");
        assert_eq!(grant.url, format!("http://127.0.0.1:{}/mcp", server.port()));
        let auth = format!("Bearer {}", grant.token);
        let (status, body) = http(
            server.port(),
            "POST",
            "/mcp",
            &[("Authorization", &auth)],
            INIT,
        );
        assert_eq!(status, 200);
        let v: serde_json::Value = serde_json::from_str(&body).unwrap();
        assert_eq!(v["result"]["protocolVersion"], "2025-06-18");
        let note = r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#;
        assert_eq!(
            http(
                server.port(),
                "POST",
                "/mcp",
                &[("Authorization", &auth)],
                note
            )
            .0,
            202
        );
        server.revoke(&f.caller.session_id);
        let (status, body) = http(
            server.port(),
            "POST",
            "/mcp",
            &[("Authorization", &auth)],
            INIT,
        );
        assert_eq!(
            (status, body.as_str()),
            (401, r#"{"error":"token inválido"}"#)
        );
    }

    #[test]
    fn rejects_wrong_path_method_origin_and_token() {
        let f = tracker_fx();
        let server = McpServer::start(f.tracker.clone()).unwrap();
        let grant = server.grant(f.caller.clone()).unwrap();
        let auth = format!("Bearer {}", grant.token);
        let port = server.port();
        assert_eq!(
            http(port, "POST", "/otra", &[("Authorization", &auth)], INIT).0,
            404
        );
        assert_eq!(
            http(port, "GET", "/mcp", &[("Authorization", &auth)], "").0,
            405
        );
        let evil = [
            ("Authorization", auth.as_str()),
            ("Origin", "http://evil.example"),
        ];
        assert_eq!(http(port, "POST", "/mcp", &evil, INIT).0, 403);
        let local = format!("http://localhost:{port}");
        let ok = [("Authorization", auth.as_str()), ("Origin", local.as_str())];
        assert_eq!(http(port, "POST", "/mcp", &ok, INIT).0, 200);
        assert_eq!(http(port, "POST", "/mcp", &[], INIT).0, 401);
        assert_eq!(
            http(
                port,
                "POST",
                "/mcp",
                &[("Authorization", "Bearer otro")],
                INIT
            )
            .0,
            401
        );
    }

    #[test]
    fn the_gate_checks_size_and_ignores_the_query() {
        let f = tracker_fx();
        let tokens: Tokens = Mutex::default();
        tokens.lock().unwrap().insert("t".into(), f.caller.clone());
        assert_eq!(
            gate(
                &Method::Post,
                "/mcp",
                None,
                Some("Bearer t"),
                Some(MAX_BODY + 1),
                1,
                &tokens
            ),
            Gate::Reject(413, "cuerpo demasiado grande")
        );
        assert_eq!(
            gate(
                &Method::Post,
                "/mcp?x=1",
                None,
                Some("Bearer t"),
                Some(10),
                1,
                &tokens
            ),
            Gate::Pass(f.caller.clone())
        );
    }

    #[test]
    fn every_grant_gets_its_own_token() {
        let f = tracker_fx();
        let server = McpServer::start(f.tracker.clone()).unwrap();
        let a = server.grant(f.caller.clone()).unwrap();
        let b = server.grant(f.caller.clone()).unwrap();
        assert_ne!(a.token, b.token);
        server.revoke(&f.caller.session_id);
        assert!(server.tokens.lock().unwrap().is_empty());
    }
}
