//! Deteksi dan pemeriksaan server LM Studio beserta daftar modelnya.
use crate::runtimeUrl::normalizeRuntimeUrl;
use serde::{Deserialize, Serialize};
use std::future::Future;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// URL LM Studio bawaan.
pub const defaultLmStudioUrl: &str = "http://localhost:1234";
/// Batas waktu pemeriksaan server.
const probeTimeout: Duration = Duration::from_secs(3);

/// Model LLM atau embedding dari LM Studio.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct runtimeModel {
    pub key: String,
    pub displayName: String,
    pub kind: String,
    pub sizeBytes: u64,
    pub maxContextLength: u64,
    pub loadedContextLength: Option<u64>,
    pub loadedParallel: Option<u64>,
    pub quantization: Option<String>,
    pub paramsString: Option<String>,
}

/// Status hasil pemeriksaan server.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub enum probeStatus {
    connected,
    notFound,
    error,
}

/// Hasil pemeriksaan satu URL runtime.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct probeResult {
    pub baseUrl: String,
    pub status: probeStatus,
    pub message: Option<String>,
    pub models: Vec<runtimeModel>,
}

/// Respons daftar model LM Studio.
#[derive(Deserialize)]
struct modelsResponse {
    models: Vec<rawModel>,
}

#[derive(Deserialize)]
/// Model di respons LM Studio.
struct rawModel {
    key: String,
    #[serde(rename = "type")]
    kind: String,
    display_name: Option<String>,
    size_bytes: Option<u64>,
    max_context_length: Option<u64>,
    #[serde(default)]
    loaded_instances: Vec<rawInstance>,
    quantization: Option<rawQuantization>,
    params_string: Option<String>,
}

#[derive(Deserialize)]
/// Instance di respons LM Studio.
struct rawInstance {
    config: Option<rawInstanceConfig>,
}

#[derive(Deserialize)]
/// Konfigurasi instance di respons LM Studio.
struct rawInstanceConfig {
    context_length: Option<u64>,
    parallel: Option<u64>,
}

#[derive(Deserialize)]
/// Kuantisasi di respons LM Studio.
struct rawQuantization {
    name: Option<String>,
}

/// Mengurai daftar model dan hanya menyimpan tipe llm dan embedding.
pub fn parseModels(body: &str) -> Result<Vec<runtimeModel>, String> {
    let parsed: modelsResponse =
        serde_json::from_str(body).map_err(|error| format!("unexpected response from LM Studio: {error}"))?;
    Ok(parsed
        .models
        .into_iter()
        .filter(|model| model.kind == "llm" || model.kind == "embedding")
        .map(|model| runtimeModel {
            displayName: model.display_name.unwrap_or_else(|| model.key.clone()),
            kind: model.kind,
            sizeBytes: model.size_bytes.unwrap_or(0),
            maxContextLength: model.max_context_length.unwrap_or(0),
            loadedContextLength: model
                .loaded_instances
                .iter()
                .find_map(|instance| instance.config.as_ref()?.context_length),
            loadedParallel: model.loaded_instances.iter().find_map(|instance| instance.config.as_ref()?.parallel),
            quantization: model.quantization.and_then(|quantization| quantization.name),
            paramsString: model.params_string,
            key: model.key,
        })
        .collect())
}

/// Memeriksa satu URL: tidak menjawab berarti notFound, respons tidak terduga berarti error.
pub async fn probe(baseUrl: &str) -> probeResult {
    let result = |status, message: Option<String>, models| probeResult {
        baseUrl: baseUrl.to_string(),
        status,
        message,
        models,
    };
    let client = match reqwest::Client::builder().timeout(probeTimeout).no_proxy().build() {
        Ok(client) => client,
        Err(error) => return result(probeStatus::error, Some(error.to_string()), Vec::new()),
    };
    let response = match client.get(format!("{baseUrl}/api/v1/models")).send().await {
        Ok(response) => response,
        Err(error) if error.is_connect() || error.is_timeout() => {
            return result(probeStatus::notFound, Some(error.to_string()), Vec::new());
        }
        Err(error) => return result(probeStatus::error, Some(error.to_string()), Vec::new()),
    };
    if !response.status().is_success() {
        let status = response.status().as_u16();
        return result(probeStatus::error, Some(format!("LM Studio answered HTTP {status}")), Vec::new());
    }
    match response.text().await.map_err(|error| error.to_string()).and_then(|body| parseModels(&body)) {
        Ok(models) => result(probeStatus::connected, None, models),
        Err(message) => result(probeStatus::error, Some(message), Vec::new()),
    }
}

/// Path config server LM Studio.
pub fn lmStudioConfigPath() -> Option<PathBuf> {
    Some(dirs::home_dir()?.join(".lmstudio").join(".internal").join("http-server-config.json"))
}

/// Mengambil URL dari config LM Studio, atau None jika tidak terbaca.
pub fn urlFromLmStudioConfig(path: &Path) -> Option<String> {
    let config: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(path).ok()?).ok()?;
    let port = config.get("port")?.as_u64().filter(|port| (1..=65535).contains(port))?;
    let host = match config.get("networkInterface").and_then(|value| value.as_str()) {
        None | Some("") | Some("0.0.0.0") => "localhost",
        Some(interface) => interface,
    };
    normalizeRuntimeUrl(&format!("http://{host}:{port}")).ok()
}

/// Menyusun URL kandidat: tersimpan, config LM Studio, lalu bawaan, tanpa duplikat.
pub fn candidateUrls(saved: Option<&str>, lmStudioConfig: Option<&Path>) -> Vec<String> {
    let mut urls = Vec::new();
    let fromConfig = lmStudioConfig.and_then(urlFromLmStudioConfig);
    for url in [saved.map(str::to_string), fromConfig, Some(defaultLmStudioUrl.to_string())].into_iter().flatten() {
        if !urls.contains(&url) {
            urls.push(url);
        }
    }
    urls
}

/// Mengembalikan kandidat pertama yang tersambung, atau hasil kandidat pertama.
pub async fn detect<F, Fut>(candidates: &[String], probeUrl: F) -> probeResult
where
    F: Fn(String) -> Fut,
    Fut: Future<Output = probeResult>,
{
    let mut first = None;
    for url in candidates {
        let result = probeUrl(url.clone()).await;
        if result.status == probeStatus::connected {
            return result;
        }
        first.get_or_insert(result);
    }
    match first {
        Some(result) => result,
        None => probeUrl(defaultLmStudioUrl.to_string()).await,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;

    /// Respons daftar model LM Studio untuk tes.
    const fixture: &str = include_str!("../tests/fixtures/lmStudioModels.json");

    /// Respons daftar model tercatat diurai.
    #[test]
    fn parsesRecordedModelsResponse() {
        let models = parseModels(fixture).unwrap();
        let gemma = models.iter().find(|model| model.key == "google/gemma-4-e2b").unwrap();
        assert_eq!(gemma.kind, "llm");
        assert_eq!(gemma.sizeBytes, 4_414_806_160);
        assert_eq!(gemma.loadedContextLength, Some(131_072));
        assert_eq!(gemma.loadedParallel, Some(4));
        assert_eq!(gemma.quantization.as_deref(), Some("Q4_K_M"));
        let llama = models.iter().find(|model| model.key == "meta-llama-3.1-8b-instruct").unwrap();
        assert_eq!(llama.loadedContextLength, None);
        let embedding = models.iter().find(|model| model.kind == "embedding").unwrap();
        assert_eq!(embedding.key, "text-embedding-nomic-embed-text-v1.5");
        assert_eq!(embedding.maxContextLength, 2048);
    }

    /// Tipe model lain diabaikan dan JSON tak terduga ditolak.
    #[test]
    fn ignoresOtherModelTypesAndRejectsUnexpectedJson() {
        let body = r#"{"models":[{"key":"a","type":"vlm"},{"key":"b","type":"llm"}]}"#;
        let models = parseModels(body).unwrap();
        assert_eq!(models.len(), 1);
        assert_eq!(models[0].displayName, "b");
        assert!(parseModels(r#"{"data":[]}"#).is_err());
    }

    /// Menjalankan server HTTP sekali pakai dengan status dan body tertentu.
    fn serveOnce(status: &str, body: &'static str) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://127.0.0.1:{}", listener.local_addr().unwrap().port());
        let status = status.to_string();
        std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut buffer = [0u8; 1024];
            let _ = stream.read(&mut buffer);
            let reply = format!(
                "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            stream.write_all(reply.as_bytes()).unwrap();
        });
        url
    }

    /// Pemeriksaan melaporkan connected beserta modelnya.
    #[tokio::test]
    async fn probeReportsConnectedWithModels() {
        let url = serveOnce("200 OK", fixture);
        let result = probe(&url).await;
        assert_eq!(result.status, probeStatus::connected);
        assert_eq!(result.models.len(), 4);
    }

    /// Pemeriksaan melaporkan error untuk respons buruk.
    #[tokio::test]
    async fn probeReportsErrorForBadResponses() {
        assert_eq!(probe(&serveOnce("500 Internal Server Error", "{}")).await.status, probeStatus::error);
        assert_eq!(probe(&serveOnce("200 OK", "not json")).await.status, probeStatus::error);
    }

    /// Pemeriksaan melaporkan notFound jika tidak ada server.
    #[tokio::test]
    async fn probeReportsNotFoundWhenNothingListens() {
        let port = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
        let result = probe(&format!("http://127.0.0.1:{port}")).await;
        assert_eq!(result.status, probeStatus::notFound);
        assert!(result.message.is_some());
    }

    /// Config LM Studio dibaca dan file rusak ditoleransi.
    #[test]
    fn readsLmStudioConfigAndToleratesBrokenFiles() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("http-server-config.json");
        std::fs::write(&path, r#"{"port":505,"networkInterface":"127.0.0.1","cors":false}"#).unwrap();
        assert_eq!(urlFromLmStudioConfig(&path).as_deref(), Some("http://127.0.0.1:505"));
        std::fs::write(&path, r#"{"port":1235,"networkInterface":"0.0.0.0"}"#).unwrap();
        assert_eq!(urlFromLmStudioConfig(&path).as_deref(), Some("http://localhost:1235"));
        for broken in ["", "{", r#"{"port":"505"}"#, r#"{"port":0}"#, r#"{"port":505,"networkInterface":"8.8.8.8"}"#] {
            std::fs::write(&path, broken).unwrap();
            assert_eq!(urlFromLmStudioConfig(&path), None, "{broken}");
        }
        assert_eq!(urlFromLmStudioConfig(&dir.path().join("missing.json")), None);
    }

    /// Urutan kandidat benar dan tanpa duplikat.
    #[test]
    fn candidatesFollowOnb06aOrderWithoutDuplicates() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.json");
        std::fs::write(&path, r#"{"port":505,"networkInterface":"127.0.0.1"}"#).unwrap();
        assert_eq!(
            candidateUrls(Some("http://192.168.1.5:1234"), Some(&path)),
            ["http://192.168.1.5:1234", "http://127.0.0.1:505", "http://localhost:1234"]
        );
        assert_eq!(candidateUrls(Some("http://localhost:1234"), None), ["http://localhost:1234"]);
    }

    /// Deteksi memilih kandidat pertama yang tersambung.
    #[tokio::test]
    async fn detectPrefersFirstConnectedCandidate() {
        let candidates = vec!["http://a".to_string(), "http://b".to_string(), "http://c".to_string()];
        let fake = |status| {
            move |url: String| async move {
                probeResult {
                    status: if url == "http://b" { status } else { probeStatus::notFound },
                    baseUrl: url,
                    message: None,
                    models: Vec::new(),
                }
            }
        };
        assert_eq!(detect(&candidates, fake(probeStatus::connected)).await.baseUrl, "http://b");
        let none = detect(&candidates, fake(probeStatus::notFound)).await;
        assert_eq!((none.baseUrl.as_str(), none.status), ("http://a", probeStatus::notFound));
    }
}
