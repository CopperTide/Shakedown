//! Bounded HTTP reads using the same hosted network policy as other caller-supplied URLs.
use crate::{layer::Policy, ops::OpError, providers::reach};
use reqwest::{header::HeaderMap, Url};
use serde_json::Value;

pub(super) const LIMIT: usize = 2 * 1024 * 1024;
pub(super) struct Client {
    client: reqwest::Client,
    url: Url,
}

impl Client {
    pub fn new(url: &str, policy: &Policy) -> Result<Self, OpError> {
        let url = Url::parse(url)
            .map_err(|_| OpError::bad_request("Enter an absolute connector URL."))?;
        reach::reachable_as(&url, policy, "a connector").map_err(OpError::bad_request)?;
        if url.fragment().is_some() {
            return Err(OpError::bad_request(
                "Connector URLs cannot contain fragments.",
            ));
        }
        let builder = reqwest::Client::builder().timeout(std::time::Duration::from_secs(15));
        let client = reach::guard(builder, policy)
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .map_err(|_| OpError::bad_request("Could not create discovery client."))?;
        Ok(Self { client, url })
    }

    fn request(&self, method: reqwest::Method, token: Option<&str>) -> reqwest::RequestBuilder {
        let req = self.client.request(method, self.url.clone());
        match token {
            Some(token) => req.bearer_auth(token),
            None => req,
        }
    }

    pub async fn openapi(&self, token: Option<&str>) -> Result<Value, OpError> {
        let req = self
            .request(reqwest::Method::GET, token)
            .header("Accept", "application/swagger+json, application/json");
        let response = send(req).await?;
        let bytes = body(response).await?;
        serde_json::from_slice(&bytes)
            .map_err(|_| OpError::bad_request("The endpoint did not return OpenAPI JSON."))
    }

    pub async fn rpc(
        &self,
        token: Option<&str>,
        headers: HeaderMap,
        message: &Value,
    ) -> Result<reqwest::Response, OpError> {
        send(
            self.request(reqwest::Method::POST, token)
                .headers(headers)
                .header("Accept", "application/json, text/event-stream")
                .json(message),
        )
        .await
    }
}

async fn send(request: reqwest::RequestBuilder) -> Result<reqwest::Response, OpError> {
    let response = request.send().await.map_err(|_| {
        OpError::bad_request("Cannot reach connector; check its URL and network access.")
    })?;
    if !response.status().is_success() {
        return Err(OpError::bad_request(format!("Connector returned HTTP {}. Check credentials, permissions and endpoint URL; redirects are not followed.", response.status().as_u16())));
    }
    Ok(response)
}

pub(super) async fn body(mut response: reqwest::Response) -> Result<Vec<u8>, OpError> {
    let mut bytes = vec![];
    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(|_| OpError::bad_request("Could not read connector response."))?
    {
        if bytes.len() + chunk.len() > LIMIT {
            return Err(OpError::bad_request(
                "Schema exceeds 2 MB; select fewer API areas.",
            ));
        }
        bytes.extend_from_slice(&chunk);
    }
    Ok(bytes)
}
