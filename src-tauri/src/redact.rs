//! `Redacted<T>` keeps speech content out of logs (Requirement 13.4, Property 18).
//! It deliberately does not implement `Serialize`; use `expose` at the one place text must leave memory.

use std::fmt;

#[derive(Clone, PartialEq, Eq)]
pub struct Redacted<T>(T);

impl<T> Redacted<T> {
    pub fn new(value: T) -> Self {
        Self(value)
    }

    pub fn expose(&self) -> &T {
        &self.0
    }

    pub fn into_inner(self) -> T {
        self.0
    }
}

impl<T> fmt::Debug for Redacted<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("<redacted>")
    }
}

impl<T> fmt::Display for Redacted<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("<redacted>")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn redacted_never_prints() {
        let secret = "deploy ke production sekarang";
        let r = Redacted::new(secret.to_string());
        assert_eq!(format!("{r}"), "<redacted>");
        assert_eq!(format!("{r:?}"), "<redacted>");
        assert_eq!(format!("{r:#?}"), "<redacted>");
        assert_eq!(format!("{:?}", Some(&r)), "Some(<redacted>)");
        assert_eq!(r.expose(), secret);
    }
}
