use serde_json::Value;

#[derive(Debug)]
pub struct HttpError {
    pub message: String,
}

impl std::fmt::Display for HttpError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.message)
    }
}

pub fn request_json(
    method: &str,
    url: &str,
    headers: &[(&str, String)],
    body: Option<Value>,
) -> Result<Value, HttpError> {
    let mut request = match method {
        "POST" => ureq::post(url),
        _ => ureq::get(url),
    };
    for (name, value) in headers {
        request = request.set(name, value);
    }
    let request = request.timeout(std::time::Duration::from_secs(25));
    let response = if let Some(payload) = body {
        request.send_json(payload)
    } else {
        request.call()
    };
    match response {
        Ok(resp) => resp.into_json::<Value>().map_err(|error| HttpError {
            message: format!("响应无法解析：{error}"),
        }),
        Err(ureq::Error::Status(code, _)) => Err(HttpError {
            message: format!("HTTP {code}"),
        }),
        Err(error) => Err(HttpError {
            message: format!("网络错误：{error}"),
        }),
    }
}
