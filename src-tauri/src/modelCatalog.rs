//! Penanda model: Fits/Tight/Too large (SET-05, Architecture.md bagian 9.1), label
//! "Tested with Arunika" (SET-05a), dan prefiks embedding per model (SRS bagian 4.1).

use crate::runtimeProbe::runtimeModel;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub enum modelFit {
    fits,
    tight,
    tooLarge,
}

const gigabyte: f64 = 1e9;

/// Perkiraan memori yang dibutuhkan: size_bytes x 1.1 + 0.5 GB. Context window sengaja
/// tidak dihitung; alasannya ada di Architecture.md bagian 9.1.
pub fn estimatedBytes(sizeBytes: u64) -> u64 {
    (sizeBytes as f64 * 1.1 + 0.5 * gigabyte) as u64
}

/// None jika VRAM tidak terbaca (SET-05b). Model yang sedang dimuat selalu Fits.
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

#[derive(Deserialize)]
struct testedList {
    models: Vec<testedEntry>,
}

#[derive(Deserialize)]
struct testedEntry {
    id: String,
}

/// Daftar model yang lolos eval, dibundel saat build (SET-05a).
pub fn testedModelIds(json: &str) -> Vec<String> {
    serde_json::from_str::<testedList>(json).map(|list| list.models.into_iter().map(|entry| entry.id).collect()).unwrap_or_default()
}

pub fn bundledTestedModelIds() -> Vec<String> {
    testedModelIds(include_str!("../resources/testedModels.json"))
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct embeddingPrefixes {
    pub document: String,
    pub query: String,
}

#[derive(Deserialize)]
struct prefixRules {
    rules: Vec<prefixRule>,
}

#[derive(Deserialize)]
struct prefixRule {
    #[serde(rename = "match")]
    pattern: String,
    document: String,
    query: String,
}

/// Prefiks untuk model embedding. Key LM Studio bisa berbeda antar unduhan
/// (misalnya `text-embedding-nomic-embed-text-v1.5`), jadi dicocokkan dengan substring.
pub fn prefixesFor(modelKey: &str, rulesJson: &str) -> embeddingPrefixes {
    let key = modelKey.to_ascii_lowercase();
    serde_json::from_str::<prefixRules>(rulesJson)
        .ok()
        .and_then(|rules| rules.rules.into_iter().find(|rule| key.contains(&rule.pattern)))
        .map(|rule| embeddingPrefixes { document: rule.document, query: rule.query })
        .unwrap_or_default()
}

pub fn bundledPrefixesFor(modelKey: &str) -> embeddingPrefixes {
    prefixesFor(modelKey, include_str!("../resources/embeddingPrefixes.json"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtimeProbe::parseModels;

    const fixture: &str = include_str!("../tests/fixtures/lmStudioModels.json");
    const mib: u64 = 1024 * 1024;

    fn model(key: &str) -> runtimeModel {
        parseModels(fixture).unwrap().into_iter().find(|model| model.key == key).unwrap()
    }

    fn unloaded(key: &str) -> runtimeModel {
        runtimeModel { loadedContextLength: None, ..model(key) }
    }

    #[test]
    fn matchesTheWorkedExamplesInArchitecture() {
        // VRAM dari DXGI di mesin uji: 5920 MiB (nvidia-smi melaporkan 6141 MiB termasuk memori cadangan driver).
        for vram in [5920 * mib, 6141 * mib] {
            assert_eq!(classifyFit(&unloaded("google/gemma-4-e2b"), Some(vram), 4_000_000_000), Some(modelFit::fits));
            assert_eq!(
                classifyFit(&unloaded("meta-llama-3.1-8b-instruct"), Some(vram), 4_000_000_000),
                Some(modelFit::tight)
            );
        }
        assert_eq!(estimatedBytes(4_414_806_160), 5_356_286_776);
    }

    #[test]
    fn tooLargeWhenNeitherVramNorHalfFreeRamIsEnough() {
        assert_eq!(
            classifyFit(&unloaded("meta-llama-3.1-8b-instruct"), Some(4096 * mib), 1_000_000_000),
            Some(modelFit::tooLarge)
        );
    }

    #[test]
    fn loadedModelsAlwaysFit() {
        let mut big = model("google/gemma-4-e2b");
        big.sizeBytes = 50_000_000_000;
        assert_eq!(classifyFit(&big, Some(4096 * mib), 0), Some(modelFit::fits));
    }

    #[test]
    fn unknownVramHidesTheFit() {
        assert_eq!(classifyFit(&model("google/gemma-4-e2b"), None, 8_000_000_000), None);
    }

    #[test]
    fn readsTestedModelsAndToleratesBadJson() {
        let json = r#"{"updatedAt":"2026-11-18","models":[{"id":"google/gemma-4-e2b","role":"chat","evalRun":"x"}]}"#;
        assert_eq!(testedModelIds(json), ["google/gemma-4-e2b"]);
        assert!(testedModelIds("{").is_empty());
        // Daftar bawaan masih kosong sampai eval pertama lolos (NFR-QUAL-02).
        assert!(bundledTestedModelIds().is_empty());
    }

    #[test]
    fn nomicGetsSearchPrefixesAndOthersGetNone() {
        let prefixes = bundledPrefixesFor("text-embedding-nomic-embed-text-v1.5");
        assert_eq!(prefixes.document, "search_document: ");
        assert_eq!(prefixes.query, "search_query: ");
        assert_eq!(bundledPrefixesFor("text-embedding-bge-small"), embeddingPrefixes::default());
    }
}
