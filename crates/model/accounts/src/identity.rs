/*
+ Authors: 	Ran# <ran.hash@proton.me>
+ Created: 	2026/12/24 13:02:54.119912
+ Revised: 	2026/12/24 13:03:03.441160
*/

//! What an account is known by: an email address and a display name.

use std::fmt;

const EMAIL_MAX: usize = 254;
const NAME_MAX: usize = 60;

/// Text that can't be an email address or a name.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum InvalidIdentity {
    /// Not an address mail can be sent to.
    #[error("That isn't an email address.")]
    Email,
    /// Empty, too long or with control characters.
    #[error("A display name has 1 to 60 characters.")]
    DisplayName,
}

/// An email address in lower case. Only ASCII, so no two addresses look the same.
#[derive(Clone, PartialEq, Eq, Hash)]
pub struct Email(String);

impl Email {
    /// Reads an address: spaces around it and the case don't matter.
    pub fn parse(text: &str) -> Result<Self, InvalidIdentity> {
        let text = text.trim().to_ascii_lowercase();
        let (user, domain) = text.split_once('@').ok_or(InvalidIdentity::Email)?;
        let labels_filled = domain.contains('.') && domain.split('.').all(|label| !label.is_empty());
        let domain_plain = domain
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-');
        let printable = text.bytes().all(|b| b.is_ascii_graphic());
        if user.is_empty() || !labels_filled || !domain_plain || !printable || text.len() > EMAIL_MAX {
            return Err(InvalidIdentity::Email);
        }
        Ok(Self(text))
    }

    /// The address.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Personal data stays out of logs.
impl fmt::Debug for Email {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Email(…)")
    }
}

/// The name others see.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DisplayName(String);

impl DisplayName {
    /// Reads a name, without the spaces around it.
    pub fn parse(text: &str) -> Result<Self, InvalidIdentity> {
        let text = text.trim();
        let length = text.chars().count();
        if !(1..=NAME_MAX).contains(&length) || text.chars().any(char::is_control) {
            return Err(InvalidIdentity::DisplayName);
        }
        Ok(Self(text.to_owned()))
    }

    /// The name.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unit_one_address_is_one_email_however_it_is_typed() {
        let typed = Email::parse("  Someone@Example.ORG ").unwrap();
        assert_eq!(typed, Email::parse("someone@example.org").unwrap());
        assert!(!format!("{typed:?}").contains("someone"));
    }

    #[test]
    fn unit_what_is_no_address_is_refused() {
        let long = format!("{}@example.org", "a".repeat(EMAIL_MAX));
        for text in [
            "",
            "a",
            "@b.c",
            "a@",
            "a@b",
            "a@b..c",
            "a@b.c@d.e",
            "a b@c.d",
            "ñ@example.org",
            &long,
        ] {
            assert_eq!(Email::parse(text), Err(InvalidIdentity::Email), "{text}");
        }
    }

    #[test]
    fn unit_names_have_1_to_60_characters() {
        assert_eq!(DisplayName::parse(" Uxía ").unwrap().as_str(), "Uxía");
        assert!(DisplayName::parse(&"ñ".repeat(60)).is_ok());
        for text in ["", "   ", "a\nb", &"ñ".repeat(61)] {
            assert_eq!(DisplayName::parse(text), Err(InvalidIdentity::DisplayName));
        }
    }
}
