use regex::Regex;

/// Instruction for masking patterns in log messages
#[derive(Debug, Clone)]
pub struct MaskingInstruction {
    pub pattern: String,
    pub regex: Regex,
    pub mask_with: String,
}

impl MaskingInstruction {
    pub fn new(pattern: &str, mask_with: &str) -> Result<Self, regex::Error> {
        let regex = Regex::new(pattern)?;
        Ok(Self {
            pattern: pattern.to_string(),
            regex,
            mask_with: mask_with.to_string(),
        })
    }

    pub fn mask(&self, content: &str, mask_prefix: &str, mask_suffix: &str) -> String {
        let mask = format!("{}{}{}", mask_prefix, self.mask_with, mask_suffix);
        self.regex.replace_all(content, mask.as_str()).to_string()
    }
}

/// Log masker that applies masking instructions to log messages
#[derive(Debug)]
pub struct LogMasker {
    pub masking_instructions: Vec<MaskingInstruction>,
    pub mask_prefix: String,
    pub mask_suffix: String,
    mask_name_to_instructions: std::collections::HashMap<String, Vec<MaskingInstruction>>,
}

impl LogMasker {
    pub fn new(
        masking_instructions: Vec<MaskingInstruction>,
        mask_prefix: &str,
        mask_suffix: &str,
    ) -> Self {
        let mut mask_name_to_instructions: std::collections::HashMap<
            String,
            Vec<MaskingInstruction>,
        > = std::collections::HashMap::new();

        for mi in &masking_instructions {
            mask_name_to_instructions
                .entry(mi.mask_with.clone())
                .or_insert_with(Vec::new)
                .push(mi.clone());
        }

        Self {
            masking_instructions,
            mask_prefix: mask_prefix.to_string(),
            mask_suffix: mask_suffix.to_string(),
            mask_name_to_instructions,
        }
    }

    pub fn mask(&self, content: &str) -> String {
        let mut masked = content.to_string();
        for mi in &self.masking_instructions {
            masked = mi.mask(&masked, &self.mask_prefix, &self.mask_suffix);
        }
        masked
    }

    pub fn mask_names(&self) -> Vec<&String> {
        self.mask_name_to_instructions.keys().collect()
    }

    pub fn instructions_by_mask_name(&self, mask_name: &str) -> Option<&Vec<MaskingInstruction>> {
        self.mask_name_to_instructions.get(mask_name)
    }
}

impl Default for LogMasker {
    fn default() -> Self {
        Self::new(Vec::new(), "<", ">")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_masking_instruction() {
        let instruction = MaskingInstruction::new(r"\d+", "NUM").unwrap();
        let result = instruction.mask("user 123 logged in", "<", ">");
        assert_eq!(result, "user <NUM> logged in");
    }

    #[test]
    fn test_log_masker() {
        let instructions = vec![
            MaskingInstruction::new(r"\d{1,3}\.\d{1,3}\.\d{1,3}\.\d{1,3}", "IP").unwrap(),
            MaskingInstruction::new(r"\d+", "NUM").unwrap(),
        ];
        let masker = LogMasker::new(instructions, "<", ">");

        let result = masker.mask("connected to 10.0.0.1 port 8080");
        assert_eq!(result, "connected to <IP> port <NUM>");
    }
}
