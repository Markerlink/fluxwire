use std::collections::HashSet;

pub struct ChatFilter {
    forbidden: HashSet<String>,
}

impl ChatFilter {
    pub fn new(words: &[String]) -> Self {
        let forbidden = words
            .iter()
            .map(|w| w.trim().to_lowercase())
            .filter(|w| !w.is_empty())
            .collect();
        Self { forbidden }
    }

    pub fn sanitize(&self, text: &str) -> String {
        if self.forbidden.is_empty() {
            return text.to_string();
        }
        let mut words: Vec<String> = text.split_whitespace().map(|s| s.to_string()).collect();
        for word in &mut words {
            let clean_word = word
                .chars()
                .filter(|c| c.is_alphanumeric())
                .collect::<String>()
                .to_lowercase();
            if self.forbidden.contains(&clean_word) {
                *word = "*".repeat(word.chars().count());
            }
        }
        words.join(" ")
    }
}
