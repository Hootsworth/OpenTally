//! Log redaction helpers ensuring sensitive accounting values are omitted from default logs.

use std::fmt;

/// Wraps sensitive financial or party values so `Debug`/`Display` emit `[REDACTED]`.
#[derive(Clone, PartialEq, Eq)]
pub struct Redacted<T>(T);

impl<T> Redacted<T> {
    #[must_use]
    pub const fn new(inner: T) -> Self {
        Self(inner)
    }

    #[must_use]
    pub const fn inner(&self) -> &T {
        &self.0
    }

    #[must_use]
    pub fn into_inner(self) -> T {
        self.0
    }
}

impl<T> fmt::Debug for Redacted<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("[REDACTED]")
    }
}

impl<T> fmt::Display for Redacted<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("[REDACTED]")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn redacted_never_leaks_inner_value() {
        let secret = Redacted::new("Acme Corp Invoice #901 INR 50000.00");
        assert_eq!(format!("{secret:?}"), "[REDACTED]");
        assert_eq!(format!("{secret}"), "[REDACTED]");
        assert_eq!(*secret.inner(), "Acme Corp Invoice #901 INR 50000.00");
    }
}
