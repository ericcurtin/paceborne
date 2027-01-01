// SPDX-License-Identifier: Apache-2.0
//! Signing in with OAuth 2.0 in the browser of the system, with a client that the user has made.

use crate::{net, secret::chance};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};
use paceborne_core::address::is_safe;
use paceborne_words::say;
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// What the downloaded file of a client says.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Client {
    pub id: String,
    /// Kept apart from the others.
    #[serde(skip)]
    pub secret: String,
    pub auth: String,
    pub token: String,
    /// The page after signing in. Empty: one on this device.
    pub back: String,
}

impl Client {
    /// `None` when the text is no such file.
    pub fn from_file(text: &str) -> Option<Client> {
        let v: Value = serde_json::from_str(text).ok()?;
        let inner = v.get("installed").or_else(|| v.get("web")).unwrap_or(&v);
        let get = |key: &str| inner.get(key).and_then(Value::as_str).unwrap_or("").to_string();
        let backs: Vec<&str> = inner
            .get("redirect_uris")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .collect();
        let here =
            |b: &&str| b.trim_end_matches('/') == "http://localhost" || b.trim_end_matches('/') == "http://127.0.0.1";
        let back = if v.get("installed").is_some() || backs.iter().any(here) { "" } else { backs.first()? };
        let c = Client {
            id: get("client_id"),
            secret: get("client_secret"),
            auth: get("auth_uri"),
            token: get("token_uri"),
            back: back.into(),
        };
        (!c.id.is_empty() && is_safe(&c.auth) && is_safe(&c.token)).then_some(c)
    }
}

/// Everything that is not a letter or a digit as its bytes.
pub fn encoded(text: &str) -> String {
    let plain = |b: u8| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~');
    text.bytes().map(|b| if plain(b) { char::from(b).to_string() } else { format!("%{b:02X}") }).collect()
}

fn form(pairs: &[(&str, &str)]) -> String {
    pairs.iter().map(|(k, v)| format!("{k}={}", encoded(v))).collect::<Vec<_>>().join("&")
}

fn decoded(text: &str) -> String {
    let bytes = text.as_bytes();
    let (mut out, mut i) = (Vec::with_capacity(bytes.len()), 0);
    while i < bytes.len() {
        let hex = bytes
            .get(i + 1..i + 3)
            .and_then(|h| std::str::from_utf8(h).ok())
            .and_then(|h| u8::from_str_radix(h, 16).ok());
        match (bytes[i], hex) {
            (b'%', Some(b)) => {
                out.push(b);
                i += 2;
            }
            (b'+', _) => out.push(b' '),
            (b, _) => out.push(b),
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// One try to sign in.
#[derive(Clone, PartialEq)]
pub struct Try {
    client: Client,
    /// Where the browser goes back to.
    back: String,
    state: String,
    verifier: String,
}

impl Try {
    /// `port` is where this app listens, for a client without a page of its own.
    pub fn new(client: Client, port: u16) -> Try {
        let back = if client.back.is_empty() { format!("http://127.0.0.1:{port}") } else { client.back.clone() };
        let random = || URL_SAFE_NO_PAD.encode(chance::<32>());
        Try { client, back, state: random(), verifier: random() }
    }

    /// Whether the browser tells this app when it is done.
    pub fn is_heard(&self) -> bool {
        self.client.back.is_empty()
    }

    /// The page to sign in on.
    pub fn page(&self, scopes: &[String]) -> String {
        let proof = ring::digest::digest(&ring::digest::SHA256, self.verifier.as_bytes());
        let pairs = form(&[
            ("response_type", "code"),
            ("client_id", &self.client.id),
            ("redirect_uri", &self.back),
            ("scope", &scopes.join(" ")),
            ("state", &self.state),
            ("code_challenge", &URL_SAFE_NO_PAD.encode(proof)),
            ("code_challenge_method", "S256"),
            // Without these two there is no key that lasts.
            ("access_type", "offline"),
            ("prompt", "consent"),
        ]);
        format!("{}?{pairs}", self.client.auth)
    }

    /// The code in the address of the page after signing in.
    pub fn code(&self, address: &str) -> Result<String, String> {
        let query = address.trim().split_once('?').map_or("", |q| q.1);
        let query = query.split('#').next().unwrap_or("");
        let get =
            |key: &str| query.split('&').filter_map(|p| p.split_once('=')).find(|p| p.0 == key).map(|p| decoded(p.1));
        if let Some(why) = get("error") {
            return Err(say!("The service said no: {}.", why.replace('_', " ")));
        }
        match get("code") {
            None => Err("This address has no code in it. Copy the whole address of the last page.".into()),
            Some(_) if get("state").as_deref() != Some(&self.state) => {
                Err("This address belongs to another try. Open the page to sign in once more.".into())
            }
            Some(code) => Ok(code),
        }
    }

    /// Changes the code into keys.
    pub fn finish(&self, code: &str) -> Result<Keys, String> {
        let c = &self.client;
        let keys = token(
            &c.token,
            &[
                ("grant_type", "authorization_code"),
                ("code", code),
                ("redirect_uri", &self.back),
                ("client_id", &c.id),
                ("client_secret", &c.secret),
                ("code_verifier", &self.verifier),
            ],
        )?;
        if keys.lasting.is_empty() {
            return Err("The service gave no key that lasts. Take Paceborne off the list of apps in your account there, and sign in again.".into());
        }
        Ok(keys)
    }
}

#[derive(Debug, Default, Deserialize)]
pub struct Keys {
    #[serde(rename = "access_token")]
    pub short: String,
    #[serde(rename = "refresh_token", default)]
    pub lasting: String,
    /// What was allowed, where the service says so.
    #[serde(default)]
    pub scope: String,
}

fn token(address: &str, pairs: &[(&str, &str)]) -> Result<Keys, String> {
    let headers = vec![("Content-Type".to_string(), "application/x-www-form-urlencoded".to_string())];
    let ask = net::Ask { url: address.into(), headers, body: Some(form(pairs)), ..net::Ask::default() };
    let (status, text) = net::wait(&ask).map_err(|_| "The service did not answer.".to_string())?;
    if status == 200 {
        return serde_json::from_str(&text).map_err(|_| "The answer of the service makes no sense.".into());
    }
    let why: Value = serde_json::from_str(&text).unwrap_or_default();
    Err(match why["error"].as_str() {
        Some("invalid_grant") => OVER.into(),
        Some(w) => say!("The service said no: {}.", w.replace('_', " ")),
        None => say!("The service said no, with the number {status}."),
    })
}

/// The key is used up, or was taken back in the account.
pub const OVER: &str = "The sign-in has run out. Sign in again.";

/// A new short key for the lasting one.
pub fn again(c: &Client, lasting: &str) -> Result<Keys, String> {
    token(
        &c.token,
        &[
            ("grant_type", "refresh_token"),
            ("refresh_token", lasting),
            ("client_id", &c.id),
            ("client_secret", &c.secret),
        ],
    )
}

/// The port for a try, and the ear on it.
pub async fn listen() -> std::io::Result<(u16, tokio::net::TcpListener)> {
    let ear = tokio::net::TcpListener::bind(("127.0.0.1", 0)).await?;
    Ok((ear.local_addr()?.port(), ear))
}

const SEEN: &str = "<!doctype html><meta charset=utf-8><meta name=viewport content='width=device-width'><title>Paceborne</title>\
<body style='font:1.2rem system-ui;display:grid;place-content:center;min-height:90vh;text-align:center;color-scheme:light dark'>\
<h1>Thank you</h1><p>Go back to Paceborne. This page can be closed.</p>";

/// Waits until the browser comes back, and gives the address it asked for.
pub async fn heard(ear: &tokio::net::TcpListener) -> std::io::Result<String> {
    use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
    loop {
        let (mut line, _) = ear.accept().await?;
        let mut all = Vec::new();
        let mut part = [0; 2048];
        // A browser can open a second line and say nothing on it.
        let read = async {
            while !all.contains(&b'\n') && all.len() < 16_384 {
                match line.read(&mut part).await {
                    Ok(n) if n > 0 => all.extend_from_slice(&part[..n]),
                    _ => break,
                }
            }
        };
        let _ = tokio::time::timeout(std::time::Duration::from_secs(3), read).await;
        let text = String::from_utf8_lossy(&all);
        let path = text.split_whitespace().nth(1).unwrap_or("").to_string();
        let asked = path.contains("code=") || path.contains("error=");
        let (status, body) = if asked { ("200 OK", SEEN) } else { ("404 Not Found", "") };
        let head = format!(
            "HTTP/1.1 {status}\r\nContent-Type: text/html\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            body.len()
        );
        let _ = line.write_all(format!("{head}{body}").as_bytes()).await;
        let _ = line.shutdown().await;
        if asked {
            return Ok(path);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FILE: &str = r#"{"web":{"client_id":"me.example","client_secret":"hush","auth_uri":"https://a.example/auth",
        "token_uri":"https://a.example/token","redirect_uris":["https://www.example.com"]}}"#;

    #[test]
    fn the_file_of_a_client_says_where_to_go() {
        let c = Client::from_file(FILE).unwrap();
        assert_eq!(
            (c.id.as_str(), c.secret.as_str(), c.back.as_str()),
            ("me.example", "hush", "https://www.example.com")
        );
        let here = FILE.replace("\"web\"", "\"installed\"").replace("https://www.example.com", "http://localhost");
        assert_eq!(Client::from_file(&here).unwrap().back, "");
        for wrong in ["", "{}", "[1]", &FILE.replace("https://a.example/token", "http://a.example/token")] {
            assert_eq!(Client::from_file(wrong), None, "{wrong}");
        }
        assert!(!serde_json::to_string(&c).unwrap().contains("hush"));
    }

    #[test]
    fn only_the_answer_to_this_try_counts() {
        let t = Try::new(Client::from_file(FILE).unwrap(), 0);
        let page = t.page(&["https://a.example/steps read".into(), "b".into()]);
        assert!(page.starts_with("https://a.example/auth?response_type=code&client_id=me.example&redirect_uri=https%3A%2F%2Fwww.example.com&"));
        assert!(page.contains("scope=https%3A%2F%2Fa.example%2Fsteps%20read%20b&") && !page.contains(&t.verifier));
        let back = format!("https://www.example.com/?state={}&code=4%2F0Ab&scope=x#", t.state);
        assert_eq!(t.code(&back).unwrap(), "4/0Ab");
        assert!(t.code("https://www.example.com/?state=other&code=1").is_err());
        assert!(t.code("https://www.example.com/").is_err());
        assert!(t.code("https://www.example.com/?error=access_denied").unwrap_err().contains("access denied"));
    }

    #[test]
    fn what_is_encoded_comes_back() {
        let odd = "a b+c/ü&=%";
        assert_eq!(encoded(odd), "a%20b%2Bc%2F%C3%BC%26%3D%25");
        assert_eq!(decoded(&encoded(odd)), odd);
        assert_eq!(decoded("%zz%4"), "%zz%4");
    }
}
