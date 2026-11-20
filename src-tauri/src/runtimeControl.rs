//! Kendali LM Studio di komputer yang sama (Milestone 6A): load dan unload model lewat
//! REST API v1, serta menyalakan dan mematikan server lewat CLI `lms`.
//! Perilaku API yang dipakai di sini diverifikasi langsung pada LM Studio 0.4.15 (Plan.md Milestone 6).

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::time::Duration;
use url::Url;

const listTimeout: Duration = Duration::from_secs(5);
/// Load menunggu sampai model selesai dimuat; model besar dari disk bisa butuh beberapa menit.
const loadTimeout: Duration = Duration::from_secs(300);
const unloadTimeout: Duration = Duration::from_secs(10);
/// `lms server start` yang juga menyalakan LM Studio butuh sekitar 12 detik di mesin uji.
const serverStartTimeout: Duration = Duration::from_secs(90);
const serverStopTimeout: Duration = Duration::from_secs(15);

#[derive(Debug, Clone, PartialEq)]
pub struct loadedInstance {
    pub modelKey: String,
    pub instanceId: String,
    pub contextLength: Option<u64>,
}

/// Isi `GET /api/v1/models` yang dipakai kendali runtime.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct modelsState {
    pub instances: Vec<loadedInstance>,
    /// Pasangan key dan nama tampilan semua model yang terpasang.
    pub displayNames: Vec<(String, String)>,
}

impl modelsState {
    pub fn displayName(&self, modelKey: &str) -> String {
        self.displayNames
            .iter()
            .find(|(key, _)| key == modelKey)
            .map_or_else(|| modelKey.to_string(), |(_, name)| name.clone())
    }
}

#[derive(Deserialize)]
struct modelsResponse {
    models: Vec<rawModel>,
}

#[derive(Deserialize)]
struct rawModel {
    key: String,
    display_name: Option<String>,
    #[serde(default)]
    loaded_instances: Vec<rawInstance>,
}

#[derive(Deserialize)]
struct rawInstance {
    id: String,
    config: Option<rawConfig>,
}

#[derive(Deserialize)]
struct rawConfig {
    context_length: Option<u64>,
}

/// Mengurai instance yang sedang dimuat dan nama tampilan model dari `GET /api/v1/models`.
pub fn parseModelsState(body: &str) -> Result<modelsState, String> {
    let parsed: modelsResponse =
        serde_json::from_str(body).map_err(|error| format!("unexpected response from LM Studio: {error}"))?;
    let mut state = modelsState::default();
    for model in parsed.models {
        state.displayNames.push((model.key.clone(), model.display_name.unwrap_or_else(|| model.key.clone())));
        state.instances.extend(model.loaded_instances.into_iter().map(|instance| loadedInstance {
            modelKey: model.key.clone(),
            instanceId: instance.id,
            contextLength: instance.config.and_then(|config| config.context_length),
        }));
    }
    Ok(state)
}

#[derive(Debug, Clone, PartialEq)]
pub enum modelAction {
    unload { instanceId: String },
    load { modelKey: String, contextLength: Option<u32> },
}

/// Langkah agar tepat satu instance `modelKey` termuat. Jika `contextLength` diisi, instance dengan
/// context lain dianggap tidak cocok. Memuat model yang sudah termuat membuat instance kedua (`<key>:2`),
/// jadi instance yang cocok dipakai ulang dan sisanya dilepas.
pub fn planEnsure(instances: &[loadedInstance], modelKey: &str, contextLength: Option<u32>) -> Vec<modelAction> {
    let own: Vec<&loadedInstance> = instances.iter().filter(|instance| instance.modelKey == modelKey).collect();
    let keep = own
        .iter()
        .position(|instance| contextLength.is_none_or(|wanted| instance.contextLength == Some(u64::from(wanted))));
    let mut actions: Vec<modelAction> = own
        .iter()
        .enumerate()
        .filter(|(index, _)| Some(*index) != keep)
        .map(|(_, instance)| modelAction::unload { instanceId: instance.instanceId.clone() })
        .collect();
    if keep.is_none() {
        actions.push(modelAction::load { modelKey: modelKey.to_string(), contextLength });
    }
    actions
}

/// Langkah untuk melepas semua instance `modelKey`.
pub fn planRelease(instances: &[loadedInstance], modelKey: &str) -> Vec<modelAction> {
    instances
        .iter()
        .filter(|instance| instance.modelKey == modelKey)
        .map(|instance| modelAction::unload { instanceId: instance.instanceId.clone() })
        .collect()
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub enum controlAvailability {
    available,
    /// CLI `lms` tidak ditemukan di komputer ini.
    noLms,
    /// Runtime berada di komputer lain di jaringan lokal.
    remoteRuntime,
}

/// Lokasi CLI `lms` bawaan LM Studio.
pub fn lmsPath() -> Option<PathBuf> {
    let path = dirs::home_dir()?.join(".lmstudio").join("bin").join(if cfg!(windows) { "lms.exe" } else { "lms" });
    path.is_file().then_some(path)
}

pub fn isLocalRuntime(baseUrl: &str) -> bool {
    match Url::parse(baseUrl).ok().and_then(|url| url.host_str().map(str::to_string)) {
        Some(host) => matches!(host.as_str(), "localhost" | "127.0.0.1" | "[::1]" | "::1"),
        None => false,
    }
}

pub fn availability(baseUrl: Option<&str>, lms: Option<&Path>) -> controlAvailability {
    if lms.is_none() {
        controlAvailability::noLms
    } else if baseUrl.is_some_and(|url| !isLocalRuntime(url)) {
        controlAvailability::remoteRuntime
    } else {
        controlAvailability::available
    }
}

fn portOf(baseUrl: &str) -> Option<u16> {
    Url::parse(baseUrl).ok()?.port_or_known_default()
}

fn client(timeout: Duration) -> Result<reqwest::Client, String> {
    // Proxy sistem dimatikan: koneksi hanya boleh langsung ke URL runtime (NFR-SEC-01).
    reqwest::Client::builder().timeout(timeout).no_proxy().build().map_err(|error| error.to_string())
}

/// Pesan error LM Studio (`{"error":{"message":...}}`), atau status HTTP jika body tidak terbaca.
fn errorMessage(status: u16, body: &str) -> String {
    serde_json::from_str::<serde_json::Value>(body)
        .ok()
        .and_then(|value| value["error"]["message"].as_str().map(str::to_string))
        .unwrap_or_else(|| format!("LM Studio answered HTTP {status}"))
}

async fn post(baseUrl: &str, path: &str, body: serde_json::Value, timeout: Duration) -> Result<(), String> {
    let response = client(timeout)?
        .post(format!("{baseUrl}{path}"))
        .header("Content-Type", "application/json")
        .body(body.to_string())
        .send()
        .await
        .map_err(|error| error.to_string())?;
    let status = response.status().as_u16();
    let text = response.text().await.unwrap_or_default();
    if (200..300).contains(&status) { Ok(()) } else { Err(errorMessage(status, &text)) }
}

pub async fn listModels(baseUrl: &str) -> Result<modelsState, String> {
    let response = client(listTimeout)?
        .get(format!("{baseUrl}/api/v1/models"))
        .send()
        .await
        .map_err(|error| error.to_string())?;
    let status = response.status().as_u16();
    let text = response.text().await.map_err(|error| error.to_string())?;
    if !(200..300).contains(&status) {
        return Err(errorMessage(status, &text));
    }
    parseModelsState(&text)
}

pub async fn apply(baseUrl: &str, actions: &[modelAction]) -> Result<(), String> {
    for action in actions {
        match action {
            modelAction::unload { instanceId } => {
                post(baseUrl, "/api/v1/models/unload", serde_json::json!({"instance_id": instanceId}), unloadTimeout)
                    .await?
            }
            modelAction::load { modelKey, contextLength } => {
                let mut body = serde_json::json!({"model": modelKey});
                if let Some(contextLength) = contextLength {
                    body["context_length"] = serde_json::json!(contextLength);
                }
                post(baseUrl, "/api/v1/models/load", body, loadTimeout).await?
            }
        }
    }
    Ok(())
}

/// Menjalankan `lms` tanpa memunculkan jendela konsol.
async fn runLms(lms: &Path, args: &[&str], timeout: Duration) -> Result<String, String> {
    let mut command = tokio::process::Command::new(lms);
    command.args(args).kill_on_drop(true);
    #[cfg(windows)]
    command.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    let output = tokio::time::timeout(timeout, command.output())
        .await
        .map_err(|_| format!("lms {} did not finish in {} seconds", args.join(" "), timeout.as_secs()))?
        .map_err(|error| error.to_string())?;
    let text = format!("{}{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr));
    if output.status.success() { Ok(text) } else { Err(text.trim().to_string()) }
}

/// `lms server start` juga menyalakan LM Studio (tanpa jendela) jika belum berjalan.
pub async fn startServer(lms: &Path, baseUrl: &str) -> Result<(), String> {
    let port = portOf(baseUrl).ok_or("runtime URL has no port")?.to_string();
    runLms(lms, &["server", "start", "--port", &port], serverStartTimeout).await.map(|_| ())
}

pub async fn stopServer(lms: &Path) -> Result<(), String> {
    runLms(lms, &["server", "stop"], serverStopTimeout).await.map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;

    fn instance(key: &str, id: &str, context: u64) -> loadedInstance {
        loadedInstance { modelKey: key.into(), instanceId: id.into(), contextLength: Some(context) }
    }

    #[test]
    fn parsesInstancesWithTheirIdsAndNames() {
        let body = r#"{"models":[
            {"key":"qwen","type":"llm","display_name":"Qwen 1.5B","loaded_instances":[{"id":"qwen","config":{"context_length":4096}},{"id":"qwen:2","config":{"context_length":8192}}]},
            {"key":"nomic","type":"embedding","loaded_instances":[{"id":"nomic","config":{"context_length":2048}}]},
            {"key":"llama","type":"llm"}]}"#;
        let state = parseModelsState(body).unwrap();
        assert_eq!(
            state.instances,
            [instance("qwen", "qwen", 4096), instance("qwen", "qwen:2", 8192), instance("nomic", "nomic", 2048)]
        );
        assert_eq!(state.displayName("qwen"), "Qwen 1.5B");
        assert_eq!(state.displayName("nomic"), "nomic");
        assert_eq!(state.displayName("missing"), "missing");
        assert!(parseModelsState(r#"{"data":[]}"#).is_err());
    }

    #[test]
    fn ensureLoadsOnlyWhenNoMatchingInstanceExists() {
        let load = |context| modelAction::load { modelKey: "qwen".into(), contextLength: context };
        let unload = |id: &str| modelAction::unload { instanceId: id.into() };
        assert_eq!(planEnsure(&[], "qwen", Some(8192)), [load(Some(8192))]);
        assert_eq!(planEnsure(&[instance("qwen", "qwen", 8192)], "qwen", Some(8192)), []);
        // Context berbeda: instance lama dilepas, lalu dimuat ulang dengan context Arunika.
        assert_eq!(planEnsure(&[instance("qwen", "qwen", 4096)], "qwen", Some(8192)), [unload("qwen"), load(Some(8192))]);
        // Instance ganda: yang cocok dipakai, sisanya dilepas.
        let doubled = [instance("qwen", "qwen", 4096), instance("qwen", "qwen:2", 8192)];
        assert_eq!(planEnsure(&doubled, "qwen", Some(8192)), [unload("qwen")]);
        // Embedding tanpa context: instance apa pun dipakai.
        assert_eq!(planEnsure(&[instance("nomic", "nomic", 2048)], "nomic", None), []);
        assert_eq!(planEnsure(&[instance("other", "other", 2048)], "qwen", None), [load(None)]);
    }

    #[test]
    fn releaseUnloadsEveryInstanceOfTheModel() {
        let instances = [instance("qwen", "qwen", 4096), instance("qwen", "qwen:2", 8192), instance("nomic", "nomic", 2048)];
        assert_eq!(
            planRelease(&instances, "qwen"),
            [modelAction::unload { instanceId: "qwen".into() }, modelAction::unload { instanceId: "qwen:2".into() }]
        );
        assert_eq!(planRelease(&instances, "missing"), []);
    }

    #[test]
    fn availabilityNeedsLmsAndALocalRuntime() {
        let lms = Path::new("lms.exe");
        assert_eq!(availability(Some("http://127.0.0.1:505"), Some(lms)), controlAvailability::available);
        assert_eq!(availability(Some("http://localhost:1234"), Some(lms)), controlAvailability::available);
        assert_eq!(availability(None, Some(lms)), controlAvailability::available);
        assert_eq!(availability(Some("http://192.168.1.5:1234"), Some(lms)), controlAvailability::remoteRuntime);
        assert_eq!(availability(Some("http://127.0.0.1:505"), None), controlAvailability::noLms);
        assert_eq!(portOf("http://127.0.0.1:505"), Some(505));
    }

    /// Server HTTP satu kali pakai yang mencatat request dan menjawab dengan status dan body tertentu.
    fn serveOnce(status: &'static str, body: &'static str) -> (String, std::sync::mpsc::Receiver<String>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://127.0.0.1:{}", listener.local_addr().unwrap().port());
        let (sender, receiver) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut buffer = [0u8; 4096];
            let read = stream.read(&mut buffer).unwrap();
            let _ = sender.send(String::from_utf8_lossy(&buffer[..read]).to_string());
            let reply = format!(
                "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            stream.write_all(reply.as_bytes()).unwrap();
        });
        (url, receiver)
    }

    #[tokio::test]
    async fn loadSendsModelAndContextLength() {
        let (url, request) = serveOnce("200 OK", r#"{"type":"llm","instance_id":"qwen","status":"loaded"}"#);
        apply(&url, &[modelAction::load { modelKey: "qwen".into(), contextLength: Some(8192) }]).await.unwrap();
        let request = request.recv().unwrap();
        assert!(request.starts_with("POST /api/v1/models/load"));
        assert!(request.contains(r#""context_length":8192"#) && request.contains(r#""model":"qwen""#));
    }

    #[tokio::test]
    async fn reportsLmStudioErrorMessages() {
        let (url, _) = serveOnce(
            "500 Internal Server Error",
            r#"{"error":{"type":"model_load_failed","message":"Failed to load LLM 'qwen'"}}"#,
        );
        let error = apply(&url, &[modelAction::load { modelKey: "qwen".into(), contextLength: None }]).await.unwrap_err();
        assert_eq!(error, "Failed to load LLM 'qwen'");
        let (url, request) = serveOnce("404 Not Found", "not json");
        let error = apply(&url, &[modelAction::unload { instanceId: "qwen:2".into() }]).await.unwrap_err();
        assert_eq!(error, "LM Studio answered HTTP 404");
        assert!(request.recv().unwrap().contains(r#"{"instance_id":"qwen:2"}"#));
    }
}
