use core::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ParseNumberError {
    InvalidFormat,
}

impl fmt::Display for ParseNumberError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ParseNumberError::InvalidFormat => write!(f, "invalid number format"),
        }
    }
}

/// Parse either hexadecimal (0x prefix) or decimal unsigned integers.
pub fn parse_number(input: &str) -> Result<u64, ParseNumberError> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return Err(ParseNumberError::InvalidFormat);
    }

    if let Some(rest) = trimmed
        .strip_prefix("0x")
        .or_else(|| trimmed.strip_prefix("0X"))
    {
        u64::from_str_radix(rest, 16).map_err(|_| ParseNumberError::InvalidFormat)
    } else {
        trimmed
            .parse::<u64>()
            .map_err(|_| ParseNumberError::InvalidFormat)
    }
}

/// Parse signed decimal integers.
#[allow(dead_code)] // not called yet
pub fn parse_signed_number(input: &str) -> Result<i64, ParseNumberError> {
    input
        .trim()
        .parse::<i64>()
        .map_err(|_| ParseNumberError::InvalidFormat)
}
