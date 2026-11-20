//! Anggaran prompt chat (CHT-12, NFR-PERF-07): prompt paling banyak 85% context window, sisanya
//! untuk output. Passage didahulukan menurut peringkat, lalu riwayat dari giliran paling baru.

/// Bagian context window yang boleh dipakai prompt.
pub const promptShare: f64 = 0.85;
/// Perkiraan token system prompt, format passage, dan label pertanyaan di sidecar.
pub const fixedOverheadTokens: usize = 400;

/// Tokenizer chat model tidak tersedia di Rust, jadi token diperkirakan 1 per 3 karakter. Teks
/// Inggris dan Indonesia rata-rata sekitar 4 karakter per token, sehingga perkiraan ini aman.
pub fn estimateTokens(text: &str) -> usize {
    text.chars().count().div_ceil(3)
}

pub fn promptLimit(contextWindow: u32) -> usize {
    (f64::from(contextWindow) * promptShare) as usize
}

#[derive(Debug, Clone, PartialEq)]
pub struct promptFit {
    /// Jumlah passage teratas yang dipakai.
    pub passages: usize,
    /// Jumlah pesan riwayat paling baru yang dipakai.
    pub historyMessages: usize,
}

/// `history` diurutkan dari pesan paling lama ke paling baru.
pub fn fitPrompt(contextWindow: u32, question: &str, passages: &[&str], history: &[&str]) -> promptFit {
    let limit = promptLimit(contextWindow);
    let mut used = fixedOverheadTokens + estimateTokens(question);
    let mut fit = promptFit { passages: 0, historyMessages: 0 };
    for passage in passages {
        let cost = estimateTokens(passage) + 8;
        if used + cost > limit {
            break;
        }
        used += cost;
        fit.passages += 1;
    }
    for message in history.iter().rev() {
        let cost = estimateTokens(message) + 4;
        if used + cost > limit {
            break;
        }
        used += cost;
        fit.historyMessages += 1;
    }
    fit
}

#[cfg(test)]
mod tests {
    use super::*;

    fn promptTokens(question: &str, passages: &[&str], history: &[&str], fit: &promptFit) -> usize {
        fixedOverheadTokens
            + estimateTokens(question)
            + passages[..fit.passages].iter().map(|p| estimateTokens(p) + 8).sum::<usize>()
            + history[history.len() - fit.historyMessages..].iter().map(|m| estimateTokens(m) + 4).sum::<usize>()
    }

    #[test]
    fn promptNeverExceedsEightyFivePercentOfTheContext() {
        let passage = "word ".repeat(300);
        let passages = vec![passage.as_str(); 8];
        let turn = "earlier turn ".repeat(40);
        let history = vec![turn.as_str(); 20];
        for contextWindow in [4096, 8192, 16384, 32768] {
            let fit = fitPrompt(contextWindow, "Which quantization?", &passages, &history);
            assert!(promptTokens("Which quantization?", &passages, &history, &fit) <= promptLimit(contextWindow));
        }
        let small = fitPrompt(4096, "Which quantization?", &passages, &history);
        assert!(small.passages < 8);
        let large = fitPrompt(32768, "Which quantization?", &passages, &history);
        assert_eq!((large.passages, large.historyMessages), (8, 20));
    }

    #[test]
    fn passagesComeBeforeHistoryAndNewestHistoryIsKept() {
        let passage = "p".repeat(3000);
        let passages = vec![passage.as_str(); 2];
        let history = ["old ".repeat(1000), "new".to_string()];
        let history: Vec<&str> = history.iter().map(String::as_str).collect();
        let fit = fitPrompt(4096, "Q?", &passages, &history);
        assert_eq!(fit, promptFit { passages: 2, historyMessages: 1 });
    }
}
