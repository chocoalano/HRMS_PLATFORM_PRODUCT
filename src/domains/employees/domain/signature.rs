//! Letters to be signed: what a template may hold, and how a signing moves along.

use laravel::time::Timestamp;
use laravel::time::civil::Date;

use super::DocumentKind;

/// What a template may ask to have filled in, each written `{{name}}`. The last two are of an offer
/// to a candidate; an employee's letter has no value for them.
pub const PLACEHOLDERS: [&str; 7] = [
    "full_name",
    "nik",
    "job_title",
    "start_date",
    "end_date",
    "salary",
    "offer_expires_on",
];

/// The values of one person. One that is missing stops a letter that asks for it.
#[derive(Clone, Default)]
pub struct LetterValues {
    pub full_name: Option<String>,
    pub nik: Option<String>,
    pub job_title: Option<String>,
    pub start_date: Option<Date>,
    pub end_date: Option<Date>,
    /// Written out as it is to be read, such as `Rp 5.000.000`.
    pub salary: Option<String>,
    pub offer_expires_on: Option<Date>,
}

impl LetterValues {
    fn of(&self, name: &str) -> Option<String> {
        let day = |date: Date| format!("{:02}-{:02}-{}", date.day(), date.month(), date.year());
        match name {
            "full_name" => self.full_name.clone(),
            "nik" => self.nik.clone(),
            "job_title" => self.job_title.clone(),
            "start_date" => self.start_date.map(day),
            "end_date" => self.end_date.map(day),
            "salary" => self.salary.clone(),
            "offer_expires_on" => self.offer_expires_on.map(day),
            _ => None,
        }
    }
}

/// The names between `{{` and `}}`, in the order they appear, each once.
pub fn placeholders(body: &str) -> Vec<&str> {
    let mut found = Vec::new();
    let mut rest = body;
    while let Some(open) = rest.find("{{") {
        let Some(length) = rest[open + 2..].find("}}") else {
            break;
        };
        let name = rest[open + 2..open + 2 + length].trim();
        if !found.contains(&name) {
            found.push(name);
        }
        rest = &rest[open + 4 + length..];
    }

    found
}

/// The body with every value in place, or the names of the values that are missing.
pub fn fill(body: &str, values: &LetterValues) -> Result<String, Vec<String>> {
    let mut letter = String::with_capacity(body.len());
    let mut missing = Vec::new();
    let mut rest = body;
    while let Some(open) = rest.find("{{") {
        let Some(length) = rest[open + 2..].find("}}") else {
            break;
        };
        let name = rest[open + 2..open + 2 + length].trim();
        letter.push_str(&rest[..open]);
        match values.of(name) {
            Some(value) => letter.push_str(&value),
            None if missing.iter().any(|kept| kept == name) => {}
            None => missing.push(name.to_owned()),
        }
        rest = &rest[open + 4 + length..];
    }
    letter.push_str(rest);

    if missing.is_empty() { Ok(letter) } else { Err(missing) }
}

/// What a template says.
#[derive(Clone, Debug)]
pub struct TemplateDetails {
    pub name: String,
    pub kind: DocumentKind,
    pub body: String,
}

#[derive(Clone, Debug)]
pub struct Template {
    pub id: u64,
    pub details: TemplateDetails,
}

/// Where a letter stands. HR signs as it sends; only then may the employee read and sign.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SignatureState {
    Draft,
    Sent,
    Viewed,
    Signed,
    Declined,
}

/// What a report of the provider did.
#[derive(Debug, PartialEq, Eq)]
pub enum Applied {
    Done,
    Duplicate,
    Ignored,
}

/// What the provider reports of the employee.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SignatureReport {
    Viewed,
    Signed,
    Declined,
}

impl SignatureState {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Draft => "draft",
            Self::Sent => "sent",
            Self::Viewed => "viewed",
            Self::Signed => "signed",
            Self::Declined => "declined",
        }
    }

    pub fn parse(word: &str) -> Self {
        match word {
            "sent" => Self::Sent,
            "viewed" => Self::Viewed,
            "signed" => Self::Signed,
            "declined" => Self::Declined,
            _ => Self::Draft,
        }
    }

    /// Where the report takes a letter that stands here; `None` when it changes nothing, as for a
    /// letter not yet sent or already settled.
    pub const fn after(self, report: SignatureReport) -> Option<Self> {
        match (self, report) {
            (Self::Sent, SignatureReport::Viewed) => Some(Self::Viewed),
            (Self::Sent | Self::Viewed, SignatureReport::Signed) => Some(Self::Signed),
            (Self::Sent | Self::Viewed, SignatureReport::Declined) => Some(Self::Declined),
            _ => None,
        }
    }
}

impl SignatureReport {
    pub fn parse(word: &str) -> Option<Self> {
        match word {
            "viewed" => Some(Self::Viewed),
            "signed" => Some(Self::Signed),
            "declined" => Some(Self::Declined),
            _ => None,
        }
    }
}

/// One letter for one employee.
#[derive(Clone, Debug)]
pub struct SignatureRequest {
    pub id: u64,
    pub employee_id: u64,
    pub title: String,
    pub kind: DocumentKind,
    /// The template with the values in place, as it stood when the draft was made.
    pub letter: String,
    pub state: SignatureState,
    pub provider: String,
    pub provider_reference: Option<String>,
    pub requested_by_sub: String,
    pub hr_name: Option<String>,
    pub hr_signed_at: Option<Timestamp>,
    pub viewed_at: Option<Timestamp>,
    pub signer_name: Option<String>,
    pub signed_at: Option<Timestamp>,
    pub declined_at: Option<Timestamp>,
    pub decline_reason: Option<String>,
    pub document_id: Option<u64>,
    pub created_at: Timestamp,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_letter_is_filled_or_says_what_is_missing() {
        let values = LetterValues {
            full_name: Some("Sari".to_owned()),
            ..LetterValues::default()
        };

        assert_eq!(fill("Halo {{ full_name }}.", &values), Ok("Halo Sari.".to_owned()));
        assert_eq!(
            fill("{{nik}} {{job_title}} {{nik}}", &values),
            Err(vec!["nik".to_owned(), "job_title".to_owned()])
        );
        assert_eq!(placeholders("{{a}} x {{ b }} {{a}} {{"), ["a", "b"]);
    }
}
