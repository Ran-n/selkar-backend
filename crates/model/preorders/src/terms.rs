/*
+ Authors: 	Ran# <ran.hash@proton.me>
+ Created: 	2026/12/24 14:18:00.093624
+ Revised: 	2026/12/24 14:47:10.143242
*/

//! What the vendor writes about a preorder, and what may still change in each status.

use serde::{Deserialize, Deserializer, Serialize};
use time::{Date, OffsetDateTime, UtcOffset};

use crate::PreorderStatus;

const TITLE_MAX: usize = 120;
const DESCRIPTION_MAX: usize = 5000;
const PRICE_MAX: i64 = 1_000_000_000;
const QUANTITY_MAX: i32 = 1_000_000;
/// Far enough for any preorder, and every one of them can be written in an answer.
const YEARS: std::ops::Range<i32> = 2000..2200;

time::serde::format_description!(day, Date, "[year]-[month]-[day]");

fn one() -> i32 {
    1
}

/// Everything the vendor writes.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Terms {
    /// What it is.
    pub title: String,
    /// More about it.
    #[serde(default)]
    pub description: String,
    /// The price of one unit in the currency's smallest unit; only for information.
    #[serde(default)]
    pub unit_price_cents: Option<i64>,
    /// The ISO 4217 code of the price's currency.
    #[serde(default)]
    pub currency: Option<String>,
    /// How many there are; `None` is as many as are asked for.
    #[serde(default)]
    pub total_quantity: Option<i32>,
    /// The most one buyer can ask for.
    #[serde(default = "one")]
    pub max_per_buyer: i32,
    /// When sign-ups end.
    #[serde(with = "time::serde::rfc3339")]
    pub closes_at: OffsetDateTime,
    /// When the units should arrive.
    #[serde(default, with = "day::option")]
    pub expected_on: Option<Date>,
}

/// Terms that can't be kept.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum InvalidTerms {
    /// Empty, too long or with control characters.
    #[error("A title has 1 to 120 characters.")]
    Title,
    /// Too long.
    #[error("A description has at most 5000 characters.")]
    Description,
    /// Negative, too high, or without its currency.
    #[error("A price is a number of cents from 0 to 1000000000 with a currency such as EUR; or leave both empty.")]
    Price,
    /// Not a possible number of units.
    #[error("A quantity is from 1 to 1000000.")]
    Quantity,
    /// Not a day this century or the next.
    #[error("A date is from the year 2000 to 2199.")]
    Date,
}

impl Terms {
    /// The terms as they are kept, if they can be.
    pub fn checked(mut self) -> Result<Self, InvalidTerms> {
        self.title = self.title.trim().to_owned();
        self.description = self.description.trim().to_owned();
        let deadline = self.closes_at.checked_to_offset(UtcOffset::UTC);
        self.closes_at = deadline.ok_or(InvalidTerms::Date)?;
        let mut days = [Some(self.closes_at.date()), self.expected_on].into_iter().flatten();
        if days.any(|day| !YEARS.contains(&day.year())) {
            return Err(InvalidTerms::Date);
        }
        if !(1..=TITLE_MAX).contains(&self.title.chars().count()) || self.title.chars().any(char::is_control) {
            return Err(InvalidTerms::Title);
        }
        if self.description.chars().count() > DESCRIPTION_MAX || self.description.contains('\0') {
            return Err(InvalidTerms::Description);
        }
        if !self.has_valid_price() {
            return Err(InvalidTerms::Price);
        }
        let is_quantity = |quantity: i32| (1..=QUANTITY_MAX).contains(&quantity);
        if !is_quantity(self.max_per_buyer) || !self.total_quantity.is_none_or(is_quantity) {
            return Err(InvalidTerms::Quantity);
        }
        Ok(self)
    }

    fn has_valid_price(&self) -> bool {
        match (self.unit_price_cents, &self.currency) {
            (None, None) => true,
            (Some(cents), Some(currency)) => {
                let is_code = currency.len() == 3 && currency.bytes().all(|letter| letter.is_ascii_uppercase());
                (0..=PRICE_MAX).contains(&cents) && is_code
            }
            _ => false,
        }
    }
}

/// What the vendor changes. What is `None` stays; `Some(None)` empties a term that can be empty.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct Changes {
    title: Option<String>,
    description: Option<String>,
    #[serde(deserialize_with = "given")]
    unit_price_cents: Option<Option<i64>>,
    #[serde(deserialize_with = "given")]
    currency: Option<Option<String>>,
    #[serde(deserialize_with = "given")]
    total_quantity: Option<Option<i32>>,
    max_per_buyer: Option<i32>,
    #[serde(with = "time::serde::rfc3339::option")]
    closes_at: Option<OffsetDateTime>,
    #[serde(deserialize_with = "given_day")]
    expected_on: Option<Option<Date>>,
}

/// Tells an empty value from one that isn't there.
fn given<'de, T: Deserialize<'de>, D: Deserializer<'de>>(value: D) -> Result<Option<T>, D::Error> {
    T::deserialize(value).map(Some)
}

fn given_day<'de, D: Deserializer<'de>>(value: D) -> Result<Option<Option<Date>>, D::Error> {
    day::option::deserialize(value).map(Some)
}

/// Why an edit can't be done.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum EditError {
    /// The new terms can't be kept.
    #[error(transparent)]
    Invalid(#[from] InvalidTerms),
    /// That term is settled in this status.
    #[error("{0} can't change any more.")]
    Settled(&'static str),
    /// Buyers count on the units there are.
    #[error("The total can only be raised once sign-ups are closed.")]
    Lowered,
    /// Somebody has asked for more units than the new maximum.
    #[error("Someone has already asked for {0} units.")]
    BelowRequests(i32),
}

impl Terms {
    /// These terms with the changes, when `status` allows each of them.
    pub fn edited(&self, changes: Changes, status: PreorderStatus) -> Result<Self, EditError> {
        let old = self.clone();
        let new = Self {
            title: changes.title.unwrap_or(old.title),
            description: changes.description.unwrap_or(old.description),
            unit_price_cents: changes.unit_price_cents.unwrap_or(old.unit_price_cents),
            currency: changes.currency.unwrap_or(old.currency),
            total_quantity: changes.total_quantity.unwrap_or(old.total_quantity),
            max_per_buyer: changes.max_per_buyer.unwrap_or(old.max_per_buyer),
            closes_at: changes.closes_at.unwrap_or(old.closes_at),
            expected_on: changes.expected_on.unwrap_or(old.expected_on),
        };
        let new = new.checked()?;
        if let Some(settled) = self.changed(&new).find(|term| !is_editable(term, status)) {
            return Err(EditError::Settled(settled));
        }
        let is_lowered = match (self.total_quantity, new.total_quantity) {
            (Some(old), Some(new)) => new < old,
            (None, Some(_)) => true,
            (_, None) => false,
        };
        if is_lowered && !matches!(status, PreorderStatus::Draft | PreorderStatus::Open) {
            return Err(EditError::Lowered);
        }
        Ok(new)
    }

    /// The names of the terms that differ.
    fn changed(&self, new: &Self) -> impl Iterator<Item = &'static str> + use<> {
        let price = (self.unit_price_cents, &self.currency) != (new.unit_price_cents, &new.currency);
        [
            ("title", self.title != new.title),
            ("description", self.description != new.description),
            ("unit_price_cents", price),
            ("total_quantity", self.total_quantity != new.total_quantity),
            ("max_per_buyer", self.max_per_buyer != new.max_per_buyer),
            ("closes_at", self.closes_at != new.closes_at),
            ("expected_on", self.expected_on != new.expected_on),
        ]
        .into_iter()
        .filter_map(|(term, is_changed)| is_changed.then_some(term))
    }
}

/// Which terms can still change. The expected day stays open until the units arrive, because a delay is what buyers want
/// to know about.
fn is_editable(term: &str, status: PreorderStatus) -> bool {
    match status {
        PreorderStatus::Draft => true,
        PreorderStatus::Open => !matches!(term, "unit_price_cents" | "closes_at"),
        PreorderStatus::Closed | PreorderStatus::Ordered => matches!(term, "total_quantity" | "expected_on"),
        PreorderStatus::Arrived => term == "total_quantity",
        PreorderStatus::Fulfilled | PreorderStatus::Cancelled => false,
    }
}

#[cfg(test)]
mod tests {
    use time::macros::{date, datetime};

    use super::*;

    fn terms() -> Terms {
        Terms {
            title: "Caixa".into(),
            description: "Trinta e seis sobres".into(),
            unit_price_cents: Some(12_000),
            currency: Some("EUR".into()),
            total_quantity: Some(40),
            max_per_buyer: 4,
            closes_at: datetime!(2027-01-10 20:00 UTC),
            expected_on: None,
        }
    }

    #[test]
    fn unit_bad_terms_are_refused() {
        let with = |change: fn(&mut Terms)| {
            let mut terms = terms();
            change(&mut terms);
            terms.checked().map(|_| ())
        };
        assert_eq!(with(|_| ()), Ok(()));
        assert_eq!(with(|terms| terms.total_quantity = None), Ok(()));
        assert_eq!(with(|terms| terms.title = " ".into()), Err(InvalidTerms::Title));
        assert_eq!(with(|terms| terms.title = "a".repeat(121)), Err(InvalidTerms::Title));
        let long = |terms: &mut Terms| terms.description = "a".repeat(5001);
        assert_eq!(with(long), Err(InvalidTerms::Description));
        assert_eq!(with(|terms| terms.currency = None), Err(InvalidTerms::Price));
        assert_eq!(
            with(|terms| terms.currency = Some("eur".into())),
            Err(InvalidTerms::Price)
        );
        assert_eq!(
            with(|terms| terms.unit_price_cents = Some(-1)),
            Err(InvalidTerms::Price)
        );
        let ancient = |terms: &mut Terms| terms.closes_at = datetime!(0000-01-01 0:00 +1);
        let endless = |terms: &mut Terms| terms.closes_at = datetime!(9999-12-31 23:59 -1);
        assert_eq!(
            (with(ancient), with(endless)),
            (Err(InvalidTerms::Date), Err(InvalidTerms::Date))
        );
        assert_eq!(
            with(|terms| terms.expected_on = Some(date!(1999 - 12 - 31))),
            Err(InvalidTerms::Date)
        );
        assert_eq!(with(|terms| terms.max_per_buyer = 0), Err(InvalidTerms::Quantity));
        assert_eq!(
            with(|terms| terms.total_quantity = Some(0)),
            Err(InvalidTerms::Quantity)
        );
    }

    fn with(change: fn(&mut Changes)) -> Changes {
        let mut changes = Changes::default();
        change(&mut changes);
        changes
    }

    #[test]
    fn unit_each_status_settles_more_terms() {
        use PreorderStatus::{Arrived, Closed, Draft, Open, Ordered};
        let deadline = |new: &mut Changes| new.closes_at = Some(datetime!(2027-02-01 0:00 UTC));
        let day = |new: &mut Changes| new.expected_on = Some(Some(date!(2027 - 03 - 01)));
        let cases = [
            (with(|new| new.title = Some("Outra".into())), vec![Draft, Open]),
            (with(|new| new.unit_price_cents = Some(Some(1))), vec![Draft]),
            (with(deadline), vec![Draft]),
            (with(day), vec![Draft, Open, Closed, Ordered]),
            (with(|new| new.max_per_buyer = Some(1)), vec![Draft, Open]),
            (
                with(|new| new.total_quantity = Some(Some(41))),
                vec![Draft, Open, Closed, Ordered, Arrived],
            ),
            (with(|_| ()), PreorderStatus::ALL.to_vec()),
        ];
        for (changes, allowed) in cases {
            for status in PreorderStatus::ALL {
                let edited = terms().edited(changes.clone(), status);
                assert_eq!(
                    edited.is_ok(),
                    allowed.contains(&status),
                    "{changes:?} while {status:?}"
                );
            }
        }
    }

    #[test]
    fn unit_the_total_never_goes_down_after_sign_ups_close() {
        let to = |total| Changes {
            total_quantity: Some(total),
            ..Changes::default()
        };
        let closed = PreorderStatus::Closed;
        assert_eq!(terms().edited(to(Some(39)), closed), Err(EditError::Lowered));
        let unlimited = terms().edited(to(None), closed).unwrap();
        assert_eq!(unlimited.total_quantity, None);
        assert_eq!(unlimited.edited(to(Some(1000)), closed), Err(EditError::Lowered));
        assert!(terms().edited(to(Some(39)), PreorderStatus::Open).is_ok());
    }
}
