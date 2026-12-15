const UNITS: &[&str] = &[
    "",
    "one",
    "two",
    "three",
    "four",
    "five",
    "six",
    "seven",
    "eight",
    "nine",
    "ten",
    "eleven",
    "twelve",
    "thirteen",
    "fourteen",
    "fifteen",
    "sixteen",
    "seventeen",
    "eighteen",
    "nineteen",
];

const TENS: &[&str] = &[
    "",
    "",
    "twenty",
    "thirty",
    "forty",
    "fifty",
    "sixty",
    "seventy",
    "eighty",
    "ninety",
];

fn convert_chunk(mut num: u64) -> String {
    if num == 0 {
        return String::new();
    }
    let mut parts = Vec::new();
    if num >= 100 {
        let hundred_idx = (num / 100) as usize;
        if let Some(word) = UNITS.get(hundred_idx).filter(|s| !s.is_empty()) {
            parts.push(format!("{} hundred", word));
        }
        num %= 100;
    }
    if num >= 20 {
        let ten_idx = (num / 10) as usize;
        let mut s = TENS.get(ten_idx).copied().unwrap_or("").to_string();
        let rem = (num % 10) as usize;
        if rem > 0 {
            if let Some(u) = UNITS.get(rem).filter(|w| !w.is_empty()) {
                if !s.is_empty() {
                    s.push('-');
                }
                s.push_str(u);
            }
        }
        if !s.is_empty() {
            parts.push(s);
        }
    } else if num > 0 {
        if let Some(u) = UNITS.get(num as usize).filter(|w| !w.is_empty()) {
            parts.push((*u).to_string());
        }
    }
    parts.join(" ")
}

pub fn number_to_words(amount: f64, currency: &str) -> String {
    let curr = currency.to_uppercase();
    if !amount.is_finite() || amount == 0.0 {
        return format!("Zero {}", curr);
    }

    let abs_amount = amount.abs();
    let int_part = abs_amount.floor() as u64;
    let cents_part = ((abs_amount - int_part as f64) * 100.0).round() as u64;

    let (int_part, cents_part) = if cents_part >= 100 {
        (int_part + 1, cents_part - 100)
    } else {
        (int_part, cents_part)
    };

    let mut words = if int_part == 0 {
        "zero".to_string()
    } else {
        let millions = int_part / 1_000_000;
        let thousands = (int_part % 1_000_000) / 1000;
        let remainder = int_part % 1000;

        let mut segs = Vec::new();
        if millions > 0 {
            segs.push(format!("{} million", convert_chunk(millions)));
        }
        if thousands > 0 {
            segs.push(format!("{} thousand", convert_chunk(thousands)));
        }
        if remainder > 0 {
            segs.push(convert_chunk(remainder));
        }
        segs.join(" ")
    };

    if let Some(first) = words.get_mut(0..1) {
        first.make_ascii_uppercase();
    }

    if cents_part > 0 {
        words.push_str(&format!(" and {}/100", cents_part));
    }

    format!("{} {}", words, curr)
}

#[cfg(test)]
mod tests {
    use super::number_to_words;

    #[test]
    fn converts_zero_and_whole_amounts() {
        assert_eq!(number_to_words(0.0, "gel"), "Zero GEL");
        assert_eq!(number_to_words(1400.0, "GEL"), "One thousand four hundred GEL");
    }

    #[test]
    fn converts_fractional_and_large_amounts() {
        assert_eq!(
            number_to_words(1_234_567.89, "usd"),
            "One million two hundred thirty-four thousand five hundred sixty-seven and 89/100 USD"
        );
        assert_eq!(number_to_words(42.05, "EUR"), "Forty-two and 5/100 EUR");
    }
}
