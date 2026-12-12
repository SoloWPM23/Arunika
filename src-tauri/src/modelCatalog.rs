//! Penanda kecocokan memori model, daftar model teruji, dan prefiks embedding.
use crate::runtimeProbe::runtimeModel;
use serde::{Deserialize, Serialize};

/// Kecocokan model dengan memori komputer.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub enum modelFit {
    fits,
    tight,
    tooLarge,
}

/// Satu gigabyte dalam byte.
const gigabyte: f64 = 1e9;

/// Memperkirakan memori yang dibutuhkan model dari ukuran file-nya.
pub fn estimatedBytes(sizeBytes: u64) -> u64 {
    (sizeBytes as f64 * 1.1 + 0.5 * gigabyte) as u64
}

/// Menentukan kecocokan model; None jika VRAM tidak diketahui, Fits jika sedang dimuat.
pub fn classifyFit(model: &runtimeModel, vramBytes: Option<u64>, freeRamBytes: u64) -> Option<modelFit> {
    let vram = vramBytes? as f64;
    if model.loadedContextLength.is_some() {
        return Some(modelFit::fits);
    }
    let needed = estimatedBytes(model.sizeBytes) as f64;
    Some(if needed <= vram * 0.9 {
        modelFit::fits
    } else if needed <= vram + freeRamBytes as f64 * 0.5 {
        modelFit::tight
    } else {
        modelFit::tooLarge
    })
}

/// Isi file daftar model teruji.
#[derive(Deserialize)]
struct testedList {
    models: Vec<testedEntry>,
}

/// Satu model teruji.
#[derive(Deserialize)]
struct testedEntry {
    id: String,
}

/// Membaca id model teruji dari JSON.
pub fn testedModelIds(json: &str) -> Vec<String> {
    serde_json::from_str::<testedList>(json).map(|list| list.models.into_iter().map(|entry| entry.id).collect()).unwrap_or_default()
}

/// Membaca daftar model teruji yang dibundel.
pub fn bundledTestedModelIds() -> Vec<String> {
    testedModelIds(include_str!("../resources/testedModels.json"))
}

/// Prefiks teks dokumen dan query untuk model embedding.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct embeddingPrefixes {
    pub document: String,
    pub query: String,
}

/// Isi file aturan prefiks embedding.
#[derive(Deserialize)]
struct prefixRules {
    rules: Vec<prefixRule>,
}

/// Satu aturan prefiks dan ambang relevansi berdasarkan potongan key model.
#[derive(Deserialize)]
struct prefixRule {
    #[serde(rename = "match")]
    pattern: String,
    document: String,
    query: String,
    relevanceThreshold: Option<f64>,
}

/// Isi aturan model embedding yang dibundel.
const bundledRules: &str = include_str!("../resources/embeddingPrefixes.json");

/// Mencari aturan pertama yang potongan key-nya ada di key model.
fn ruleFor(modelKey: &str, rulesJson: &str) -> Option<prefixRule> {
    let key = modelKey.to_ascii_lowercase();
    serde_json::from_str::<prefixRules>(rulesJson).ok()?.rules.into_iter().find(|rule| key.contains(&rule.pattern))
}

/// Mencari prefiks embedding yang cocok dengan key model.
pub fn prefixesFor(modelKey: &str, rulesJson: &str) -> embeddingPrefixes {
    ruleFor(modelKey, rulesJson).map(|rule| embeddingPrefixes { document: rule.document, query: rule.query }).unwrap_or_default()
}

/// Mencari prefiks embedding dari aturan yang dibundel.
pub fn bundledPrefixesFor(modelKey: &str) -> embeddingPrefixes {
    prefixesFor(modelKey, bundledRules)
}

/// Ambang kemiripan terkalibrasi untuk model embedding; None jika model belum dikalibrasi.
pub fn bundledRelevanceThresholdFor(modelKey: &str) -> Option<f64> {
    ruleFor(modelKey, bundledRules)?.relevanceThreshold
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtimeProbe::parseModels;

    /// Respons daftar model LM Studio untuk tes.
    const fixture: &str = include_str!("../tests/fixtures/lmStudioModels.json");
    /// Satu mebibyte dalam byte.
    const mib: u64 = 1024 * 1024;

    /// Mengambil model dari fixture.
    fn model(key: &str) -> runtimeModel {
        parseModels(fixture).unwrap().into_iter().find(|model| model.key == key).unwrap()
    }

    /// Mengambil model dari fixture dalam keadaan tidak dimuat.
    fn unloaded(key: &str) -> runtimeModel {
        runtimeModel { loadedContextLength: None, ..model(key) }
    }

    /// Contoh perhitungan kecocokan menghasilkan penanda yang benar.
    #[test]
    fn matchesTheWorkedExamplesInArchitecture() {
        for vram in [5920 * mib, 6141 * mib] {
            assert_eq!(classifyFit(&unloaded("google/gemma-4-e2b"), Some(vram), 4_000_000_000), Some(modelFit::fits));
            assert_eq!(
                classifyFit(&unloaded("meta-llama-3.1-8b-instruct"), Some(vram), 4_000_000_000),
                Some(modelFit::tight)
            );
        }
        assert_eq!(estimatedBytes(4_414_806_160), 5_356_286_776);
    }

    /// Too large jika VRAM dan separuh RAM bebas tidak cukup.
    #[test]
    fn tooLargeWhenNeitherVramNorHalfFreeRamIsEnough() {
        assert_eq!(
            classifyFit(&unloaded("meta-llama-3.1-8b-instruct"), Some(4096 * mib), 1_000_000_000),
            Some(modelFit::tooLarge)
        );
    }

    /// Model yang sedang dimuat selalu Fits.
    #[test]
    fn loadedModelsAlwaysFit() {
        let mut big = model("google/gemma-4-e2b");
        big.sizeBytes = 50_000_000_000;
        assert_eq!(classifyFit(&big, Some(4096 * mib), 0), Some(modelFit::fits));
    }

    /// VRAM yang tidak diketahui menyembunyikan penanda.
    #[test]
    fn unknownVramHidesTheFit() {
        assert_eq!(classifyFit(&model("google/gemma-4-e2b"), None, 8_000_000_000), None);
    }

    /// Daftar model teruji dibaca dan JSON rusak ditoleransi.
    #[test]
    fn readsTestedModelsAndToleratesBadJson() {
        let json = r#"{"updatedAt":"2026-11-18","models":[{"id":"google/gemma-4-e2b","role":"chat","evalRun":"x"}]}"#;
        assert_eq!(testedModelIds(json), ["google/gemma-4-e2b"]);
        assert!(testedModelIds("{").is_empty());
        assert!(bundledTestedModelIds().is_empty());
    }

    /// Nomic mendapat prefiks pencarian dan model lain tidak.
    #[test]
    fn nomicGetsSearchPrefixesAndOthersGetNone() {
        let prefixes = bundledPrefixesFor("text-embedding-nomic-embed-text-v1.5");
        assert_eq!(prefixes.document, "search_document: ");
        assert_eq!(prefixes.query, "search_query: ");
        assert_eq!(bundledPrefixesFor("text-embedding-bge-small"), embeddingPrefixes::default());
    }

    /// Ambang relevansi dibaca per model, nomic v2 tidak tertukar dengan v1.5, dan model asing tanpa ambang.
    #[test]
    fn relevanceThresholdIsCalibratedPerModel() {
        assert_eq!(bundledRelevanceThresholdFor("text-embedding-bge-m3"), Some(0.48));
        assert_eq!(bundledRelevanceThresholdFor("text-embedding-nomic-embed-text-v1.5"), Some(0.62));
        assert_eq!(bundledRelevanceThresholdFor("text-embedding-nomic-embed-text-v2-moe"), Some(0.36));
        assert_eq!(bundledPrefixesFor("text-embedding-multilingual-e5-base").query, "query: ");
        assert_eq!(bundledRelevanceThresholdFor("text-embedding-bge-small"), None);
    }
}
