pub const ALPHABET: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";
pub fn valid_code(code: &str) -> bool {
    code.len() == 19
        && code.bytes().enumerate().all(|(i, b)| {
            if i % 5 == 4 {
                b == b'-'
            } else {
                ALPHABET.contains(&b)
            }
        })
}
pub fn valid_date(s: &str) -> bool {
    if s.len() != 10
        || !s.bytes().enumerate().all(|(i, b)| {
            if i == 4 || i == 7 {
                b == b'-'
            } else {
                b.is_ascii_digit()
            }
        })
    {
        return false;
    }
    let year = s[..4].parse::<u32>().unwrap();
    let month = s[5..7].parse::<u32>().unwrap();
    let day = s[8..].parse::<u32>().unwrap();
    let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let last = match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if leap => 29,
        2 => 28,
        _ => 0,
    };
    year >= 2020 && (1..=last).contains(&day)
}
pub fn payload(code: &str, issued: &str, end: &str) -> String {
    format!("GestorMedia/1|{code}|{issued}|{end}")
}
