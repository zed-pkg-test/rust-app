//! Candidate callable header normalization only. No parser admission, authority,
//! typed failure bound, ABI or executable effect guarantee.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Form { Prefix, Trailing, Annotation }

#[derive(Clone, Copy, Debug)]
pub struct Spelling<'a> { pub form: Form, pub token: &'a str }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Row(u16);

impl Row {
    // This vocabulary mask is not the compiler's inferred effect mask.
    pub fn bits(self) -> u16 { self.0 }
}

const LOWER: [&str; 12] = ["throws", "raises", "panics", "suspends", "blocking",
    "allocates", "locks", "spawns", "sends", "receives", "nondeterministic", "unsafe"];
const UPPER: [&str; 12] = ["Throws", "Raises", "Panics", "Suspends", "Blocking",
    "Allocates", "Locks", "Spawns", "Sends", "Receives", "Nondeterministic", "Unsafe"];
const INVALID: &str = "E_EFFECT_HEADER: unknown or misplaced effect";

fn decode(entry: Spelling<'_>) -> Result<u16, &'static str> {
    match entry.form {
        Form::Prefix => match entry.token {
            "susp" | "suspends" | "⧖" | "∂" => Ok(1 << 3),
            _ => Err(INVALID),
        },
        Form::Trailing if entry.token == "susp" => Ok(1 << 3),
        Form::Trailing | Form::Annotation => {
            let names = if entry.form == Form::Trailing { &LOWER } else { &UPPER };
            names.iter().position(|name| *name == entry.token)
                .map(|i| 1u16 << i).ok_or(INVALID)
        }
    }
}

pub fn normalize(entries: &[Spelling<'_>]) -> Result<Row, &'static str> {
    if entries.len() > LOWER.len() { return Err("E_EFFECT_HEADER: too many entries"); }
    let mut row = 0u16;
    for entry in entries {
        let bit = decode(*entry)?;
        if row & bit != 0 { return Err("E_EFFECT_HEADER: duplicate effect"); }
        row |= bit;
    }
    Ok(Row(row))
}

#[cfg(test)]
mod tests {
    use super::*;
    const TRAILING: [&str; 12] = ["throws", "raises", "panics", "suspends", "blocking",
        "allocates", "locks", "spawns", "sends", "receives", "nondeterministic", "unsafe"];
    const ANNOT: [&str; 12] = ["Throws", "Raises", "Panics", "Suspends", "Blocking",
        "Allocates", "Locks", "Spawns", "Sends", "Receives", "Nondeterministic", "Unsafe"];

    #[test]
    fn exhaustive_rows_and_duplicate_controls() {
        let (mut checks, mut duplicates) = (0, 0);
        for mask in 0u16..4096 {
            let mut a = Vec::new();
            let mut b = Vec::new();
            let mut mixed = Vec::new();
            for i in 0..12 {
                if mask & (1 << i) == 0 { continue; }
                let trailing = Spelling { form: Form::Trailing, token: TRAILING[i] };
                let annotation = Spelling { form: Form::Annotation, token: ANNOT[i] };
                a.push(trailing); b.push(annotation);
                mixed.push(if i == 3 { Spelling { form: Form::Prefix, token: "susp" } }
                    else if i % 2 == 0 { trailing } else { annotation });
            }
            for row in [&a, &b, &mixed] {
                assert_eq!(normalize(row).unwrap().bits(), mask); checks += 1;
            }
            for entry in b {
                let mut invalid = a.clone(); invalid.push(entry);
                assert!(normalize(&invalid).unwrap_err().starts_with("E_EFFECT_HEADER:"));
                duplicates += 1;
            }
        }
        assert_eq!((checks, duplicates), (12288, 24576));
    }

    #[test]
    fn aliases_and_malformed_entries() {
        for token in ["susp", "suspends", "⧖", "∂"] {
            let entry = Spelling { form: Form::Prefix, token };
            assert_eq!(normalize(&[entry]).unwrap().bits(), 8);
            assert!(normalize(&[entry, Spelling { form: Form::Trailing, token: "susp" }]).is_err());
        }
        assert_eq!(normalize(&[Spelling { form: Form::Trailing, token: "susp" }]).unwrap().bits(), 8);
        for (form, token) in [(Form::Annotation, "suspends"), (Form::Trailing, "Suspends"),
            (Form::Prefix, "locks"), (Form::Annotation, "Unknown"), (Form::Trailing, "suspends "),
            (Form::Trailing, ""), (Form::Annotation, "Throws(Error)")] {
            assert!(normalize(&[Spelling { form, token }]).is_err());
        }
    }
}

#[cfg(test)]
mod ordering_tests {
    use super::*;

    #[test]
    fn effect_rows_are_order_independent_and_alias_duplicates_fail() {
        let mut rows = 0;
        for mask in 0u16..4096 {
            let mut entries: Vec<_> = LOWER
                .iter()
                .enumerate()
                .filter(|(i, _)| mask & (1 << i) != 0)
                .map(|(_, token)| Spelling { form: Form::Trailing, token })
                .collect();
            entries.reverse();
            assert_eq!(normalize(&entries).unwrap().bits(), mask);
            rows += 1;
            for _ in 0..entries.len() {
                entries.rotate_left(1);
                assert_eq!(normalize(&entries).unwrap().bits(), mask);
                rows += 1;
            }
            if mask & 8 != 0 {
                for token in ["susp", "suspends", "⧖", "∂"] {
                    let mut duplicate = entries.clone();
                    duplicate.push(Spelling { form: Form::Prefix, token });
                    assert!(normalize(&duplicate).is_err());
                }
            }
        }
        assert_eq!(rows, 28672);
    }
}
