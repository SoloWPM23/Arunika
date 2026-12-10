//! Anggaran token prompt chat agar passage dan riwayat muat di context window.
/// Bagian context window yang boleh dipakai prompt.
pub const promptShare: f64 = 0.85;
/// Perkiraan token tetap untuk system prompt dan format pesan.
pub const fixedOverheadTokens: usize = 400;

/// Memperkirakan token sebagai satu token per tiga karakter.
pub fn estimateTokens(text: &str) -> usize {
    text.chars().count().div_ceil(3)
}

/// Batas token prompt untuk context window tertentu.
pub fn promptLimit(contextWindow: u32) -> usize {
    (f64::from(contextWindow) * promptShare) as usize
}

/// Jumlah passage dan pesan riwayat yang muat di prompt.
#[derive(Debug, Clone, PartialEq)]
pub struct promptFit {
    pub passages: usize,
    pub historyMessages: usize,
}

/// Mengisi prompt dengan passage lebih dulu, lalu riwayat dari yang terbaru.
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

    /// Menghitung token prompt dari hasil fitPrompt.
    fn promptTokens(question: &str, passages: &[&str], history: &[&str], fit: &promptFit) -> usize {
        fixedOverheadTokens
            + estimateTokens(question)
            + passages[..fit.passages].iter().map(|p| estimateTokens(p) + 8).sum::<usize>()
            + history[history.len() - fit.historyMessages..].iter().map(|m| estimateTokens(m) + 4).sum::<usize>()
    }

    /// Prompt tidak pernah melebihi 85% context window.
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

    /// Passage didahulukan dari riwayat dan riwayat terbaru dipertahankan.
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
