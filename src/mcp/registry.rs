use serde_json::{Value, json};
use std::sync::LazyLock;

pub enum Access<C> {
    ReadOnly,
    Preview,
    Action(fn(&C) -> bool),
}

impl<C> Access<C> {
    // All operations are confined to the VID catalog and configured EDS account.
    // Previews leave EDS unchanged but can issue a fresh single-use ID.
    fn annotations(&self) -> Value {
        let action = matches!(self, Self::Action(_));
        json!({
            "readOnlyHint": !action,
            "destructiveHint": action,
            "idempotentHint": matches!(self, Self::ReadOnly),
            "openWorldHint": false
        })
    }
}

pub struct Tool<C> {
    pub name: &'static str,
    pub description: &'static str,
    pub access: Access<C>,
    pub schema: &'static LazyLock<Value>,
    pub run: fn(&C, &Value) -> Result<Value, String>,
}

pub struct Registry<C: 'static> {
    context: C,
    tools: &'static [Tool<C>],
}

impl<C> Registry<C> {
    pub fn new(context: C, tools: &'static [Tool<C>]) -> Self {
        Self { context, tools }
    }

    // Discovery and direct calls must enforce the same policy.
    fn available(&self) -> impl Iterator<Item = &Tool<C>> {
        self.tools.iter().filter(|tool| match tool.access {
            Access::ReadOnly | Access::Preview => true,
            Access::Action(enabled) => enabled(&self.context),
        })
    }

    pub(super) fn list(&self) -> Value {
        let tools = self
            .available()
            .map(|tool| {
                json!({
                    "name": tool.name,
                    "description": tool.description,
                    "inputSchema": LazyLock::force(tool.schema),
                    "annotations": tool.access.annotations()
                })
            })
            .collect();
        Value::from_iter([("tools", Value::Array(tools))])
    }

    pub(super) fn call(&self, params: &Value) -> Result<Value, &'static str> {
        let name = params["name"].as_str().ok_or("Missing tool name")?;
        let tool = self
            .available()
            .find(|t| t.name == name)
            .ok_or("Unknown tool")?;
        let empty = json!({});
        let args = params.get("arguments").unwrap_or(&empty);
        if !args.is_object() {
            return Err("Expected an object for arguments");
        }
        Ok((tool.run)(&self.context, args).unwrap_or_else(
            |error| json!({"content":[{"type":"text","text":error}],"isError":true}),
        ))
    }
}

pub fn json_result(data: Value) -> Value {
    let mut result = json!({"content":[{"type":"text","text":data.to_string()}],"isError":false});
    result["structuredContent"] = data;
    result
}

#[cfg(test)]
#[path = "../../tests/unit/registry.rs"]
mod tests;
