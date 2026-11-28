use crate::ops::OpError;
use serde_json::{json, Value};

pub(super) fn openapi(doc: Value) -> Result<(Vec<Value>, Value), OpError> {
    if !doc["openapi"].is_string() && !doc["swagger"].is_string() {
        return Err(OpError::bad_request(
            "The endpoint is not an OpenAPI document.",
        ));
    }
    let paths = doc["paths"]
        .as_object()
        .ok_or_else(|| OpError::bad_request("OpenAPI document has no paths object."))?;
    let mut operations = vec![];
    for (path, item) in paths {
        let Some(methods) = item.as_object() else {
            continue;
        };
        for (method, op) in methods {
            if ![
                "get", "post", "put", "patch", "delete", "head", "options", "trace",
            ]
            .contains(&method.as_str())
            {
                continue;
            }
            operations.push(json!({"name":format!("{} {path}", method.to_uppercase()),
                "description":op["summary"].as_str().or(op["description"].as_str()).unwrap_or(""),
                "schema":{"operation":op,"parameters":item["parameters"]}}));
        }
    }
    Ok((
        operations,
        json!({"components":doc["components"],"definitions":doc["definitions"],"security":doc["security"]}),
    ))
}
