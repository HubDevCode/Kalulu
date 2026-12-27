//! Chi può chiedere e che cosa: lo stesso controllo per il JSON e per MCP.

use crate::clients::Clients;
use crate::http::{Request, Response};
use crate::mcp;
use serde_json::{Map, Value, json};
use std::sync::Arc;

const BASE: &str = "/api/v1/";
pub(crate) const FAILED: &str = "The operation failed.";

/// Ciò che si può fare solo se chi usa Kalulu l'ha acceso apposta.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Permits {
    pub delete: bool,
    pub microphone: bool,
}

impl Permits {
    pub fn may_delete(self) -> Result<(), Fault> {
        granted(self.delete, "Allow deleting")
    }

    pub fn may_hear(self) -> Result<(), Fault> {
        granted(self.microphone, "Allow the microphone")
    }
}

fn granted(on: bool, switch: &str) -> Result<(), Fault> {
    let how = format!(
        "Not allowed. The user must turn on \"{switch}\" in Kalulu: Settings > Connected services > Remote API."
    );
    if on { Ok(()) } else { Err(Fault::rejected(how)) }
}

/// Perché un'operazione non è riuscita. I testi li legge un programma: sono in inglese, come il protocollo.
#[derive(Debug, Clone, PartialEq)]
pub enum Fault {
    /// Si può dire a chi ha chiesto, con qualche dato in più.
    Rejected(String, Map<String, Value>),
    /// Un guasto nostro: chi ha chiesto sa solo che è successo.
    Internal(String),
}

impl Fault {
    pub fn rejected(message: impl Into<String>) -> Self {
        Self::Rejected(message.into(), Map::new())
    }
}

pub(crate) fn error_json(message: &str, details: &Map<String, Value>) -> Value {
    let mut all = Map::from_iter([("error".to_string(), json!(message))]);
    all.extend(details.clone());
    Value::Object(all)
}

#[derive(Debug, Clone)]
pub struct Operation {
    pub name: &'static str,
    pub description: &'static str,
    /// Gli argomenti, come JSON Schema.
    pub input: Value,
}

/// Quello che si può chiedere, uguale per ogni protocollo.
pub trait Operations: Send + Sync {
    fn list(&self) -> &[Operation];
    /// Il nome è uno di quelli dell'elenco.
    fn call(
        &self,
        name: &str,
        arguments: &Map<String, Value>,
        permits: Permits,
    ) -> Result<Value, Fault>;
}

/// Più gruppi di operazioni in un elenco solo. Con lo stesso nome vince il primo gruppo.
pub(crate) struct Joined {
    list: Vec<Operation>,
    groups: Vec<Arc<dyn Operations>>,
}

impl Joined {
    pub fn new(groups: Vec<Arc<dyn Operations>>) -> Self {
        let mut list: Vec<Operation> = Vec::new();
        for operation in groups.iter().flat_map(|g| g.list()) {
            if !list.iter().any(|o| o.name == operation.name) {
                list.push(operation.clone());
            }
        }
        Self { list, groups }
    }
}

impl Operations for Joined {
    fn list(&self) -> &[Operation] {
        &self.list
    }

    fn call(
        &self,
        name: &str,
        arguments: &Map<String, Value>,
        permits: Permits,
    ) -> Result<Value, Fault> {
        let owner = self
            .groups
            .iter()
            .find(|g| g.list().iter().any(|o| o.name == name));
        let missing = || Fault::Internal(format!("{name}: no group"));
        owner
            .ok_or_else(missing)?
            .call(name, arguments, permits)
    }
}

/// `None` se l'operazione non esiste.
pub(crate) fn call(
    operations: &dyn Operations,
    name: &str,
    arguments: &Map<String, Value>,
    permits: Permits,
) -> Option<Result<Value, Fault>> {
    let known = operations.list().iter().any(|o| o.name == name);
    known.then(|| operations.call(name, arguments, permits))
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub(crate) struct Access {
    pub network: bool,
    pub mcp: bool,
    pub permits: Permits,
}

fn json(status: u16, value: &Value) -> Response {
    Response {
        status,
        body: Some(value.to_string()),
    }
}

fn error(status: u16, message: &str) -> Response {
    json(status, &error_json(message, &Map::new()))
}

pub(crate) fn handle(
    operations: &dyn Operations,
    clients: &Clients,
    access: Access,
    request: &mut Request,
) -> Response {
    // I browser mandano Origin: così le pagine web restano fuori, anche con un nome che porta qui.
    if request.header("Origin").is_some() || (!request.from_here && !access.network) {
        return 403.into();
    }
    if clients
        .authenticate(request.header("Authorization"))
        .is_none()
    {
        return 401.into();
    }
    let path = request.path.split('?').next().unwrap_or_default();
    let path = path.trim_end_matches('/').to_string();
    if path == "/mcp" {
        return match access.mcp {
            true => handle_mcp(operations, access.permits, request),
            false => 404.into(),
        };
    }
    match (path.strip_prefix(BASE), request.method.as_str()) {
        (None, _) => 404.into(),
        (Some("operations"), "GET") => {
            let list = operations.list().iter().map(|o| {
                json!({ "name": o.name, "description": o.description, "input_schema": o.input })
            });
            json(200, &list.collect())
        }
        (Some("operations"), _) => 405.into(),
        (Some(name), "POST") => handle_operation(operations, name, access.permits, request),
        _ => 405.into(),
    }
}

fn handle_mcp(operations: &dyn Operations, permits: Permits, request: &mut Request) -> Response {
    // Il server non manda mai messaggi suoi: niente flussi da aprire o sessioni da chiudere.
    if request.method != "POST" {
        return 405.into();
    }
    if let Some(version) = request.header("MCP-Protocol-Version")
        && !mcp::VERSIONS.contains(&version)
    {
        return 400.into();
    }
    match (request.body)() {
        Err(status) => status.into(),
        Ok(body) => match mcp::handle(operations, &body, permits) {
            Some(reply) => json(200, &reply),
            None => 202.into(),
        },
    }
}

fn handle_operation(
    operations: &dyn Operations,
    name: &str,
    permits: Permits,
    request: &mut Request,
) -> Response {
    let body = match (request.body)() {
        Ok(body) => body,
        Err(status) => return status.into(),
    };
    let arguments = if body.trim().is_empty() {
        Map::new()
    } else {
        match serde_json::from_str(&body) {
            Ok(Value::Object(arguments)) => arguments,
            _ => return error(400, "The request body must be a JSON object."),
        }
    };
    match call(operations, name, &arguments, permits) {
        Some(Ok(value)) => json(200, &value),
        Some(Err(Fault::Rejected(message, details))) => json(400, &error_json(&message, &details)),
        Some(Err(Fault::Internal(cause))) => {
            eprintln!("remote control, {name}: {cause}");
            error(500, FAILED)
        }
        None => error(404, &format!("Unknown operation: {name}")),
    }
}
