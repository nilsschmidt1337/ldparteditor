//! Compares with answers of the original program, which `oracle/numbers` recorded.

#![allow(clippy::unwrap_used, clippy::panic, reason = "a test may stop")]

use decimal::{Decimal, Tidy, evaluate};

fn no_constants(_: &str) -> Option<Decimal> {
    None
}

/// The answer, how far the original's may be off, and whether both must be spelled the same.
fn calculate(words: &[&str]) -> Option<(String, &'static str)> {
    const EXACT: &str = "0";
    /// The original rounds its series and roots in the last of 32 digits. It also calculates short angles
    /// with fewer digits, which is a fault, so the recorded angles all have 30.
    const LAST_DIGITS: &str = "1e-26";
    if words[0] == "formula" {
        return Some((evaluate(&words[1].replace(['{', '}'], ""), &no_constants).ok()?.to_string(), "1e-9"));
    }
    if words[0] == "fromfloat" {
        return Some((Decimal::from_f64(words[1].parse::<f32>().unwrap().into()).to_string(), "1e-36"));
    }
    let a: Decimal = words[1].parse().ok()?;
    let b: Option<Decimal> = words.get(2).and_then(|word| word.parse().ok());
    let places = b.map_or(0, |b| b.to_f64() as i32);
    let (result, tolerance) = match words[0] {
        "add" => (a + b?, EXACT),
        "sub" => (a - b?, EXACT),
        "mul" => (a * b?, EXACT),
        "div" => (a.checked_div(b?)?, EXACT),
        "cmp" => (Decimal::from(a.cmp(&b?) as i32), EXACT),
        "places" => (a.round_places(places), EXACT),
        "tidy" => (a.tidy(Tidy::Usual), EXACT),
        "tidypadded" => (a.round_places(places).tidy(Tidy::Usual), EXACT),
        "fine" => (a.tidy(Tidy::Fine), EXACT),
        "sqrt" => (a.sqrt()?, LAST_DIGITS),
        "sin" => (a.sin(), LAST_DIGITS),
        "cos" => (a.cos(), LAST_DIGITS),
        "float" => return Some((format!("{:x}", a.to_f32().to_bits()), EXACT)),
        "double" => return Some((format!("{:x}", a.to_f64().to_bits()), EXACT)),
        other => panic!("unknown operation {other}"),
    };
    Some((result.to_string(), tolerance))
}

#[test]
fn calculates_like_the_original() {
    let mut wrong = Vec::new();
    for line in include_str!("numbers.tsv").lines() {
        let mut words: Vec<&str> = line.split('\t').collect();
        let expected = words.pop().unwrap();
        if words[0] == "key" {
            continue; // Checked where the key belongs, in `mesh`.
        }
        let same = match calculate(&words) {
            None => ["none", "NaN", "Infinity", words[1]].contains(&expected),
            Some((result, "0")) => result == expected,
            Some((result, tolerance)) => {
                let distance = expected.parse().map(|expected: Decimal| result.parse::<Decimal>().unwrap() - expected);
                distance.is_ok_and(|distance| distance.abs() <= tolerance.parse().unwrap())
            }
        };
        if !same {
            wrong.push(format!("{line} but was {:?}", calculate(&words)));
        }
    }
    assert!(wrong.is_empty(), "{} differ:\n{}", wrong.len(), wrong.join("\n"));
}

#[test]
fn refuses_what_is_not_a_number() {
    for text in ["", "-", ".", "1,5", "1.2.3", "abc", "1e", "1e5000", "0x10", "1 ", "NaN", "∞"] {
        assert!(text.parse::<Decimal>().is_err(), "{text}");
    }
}

#[test]
fn formulas_use_constants_and_stay_bounded() {
    let constant = |name: &str| (name == "width").then(|| "2.5".parse().unwrap());
    assert_eq!(evaluate("width * 2", &constant).unwrap(), Decimal::from(5));
    assert!(evaluate("height * 2", &constant).is_err());
    assert!(evaluate("1; 2", &constant).is_err());
    assert!(evaluate(&"(".repeat(100_000), &constant).is_err());
}

#[test]
fn what_is_typed_is_calculated_as_people_do() {
    let same = [
        ("1/2", ".5"),
        ("7 % 4 / 2", "1.5"),
        ("10,5", "10.5"),
        ("2*1,5", "3"),
        ("1/3*3", "1"),
        ("atan2(1,1)*0", "0"),
        ("deg(atan2(1,1)) + 0,5", "45.5"),
        ("sqrt(2,25)", "1.5"),
        ("0,1+0,2", ".3"),
        ("1.12345678901234567890", "1.1234567890123456789"),
    ];
    for (typed, result) in same {
        assert_eq!(
            decimal::calculate(typed).map(|value| value.stripped().to_string()),
            Ok(result.to_owned()),
            "{typed}"
        );
    }
    for wrong in ["", "1,2,3", "1,000.5", "1/0", "a", "1 2", ","] {
        assert!(decimal::calculate(wrong).is_err(), "{wrong}");
    }
}

#[test]
fn far_apart_numbers_add_up() {
    let large: Decimal = "1e300".parse().unwrap();
    let small: Decimal = "1e-300".parse().unwrap();
    assert_eq!(large + small, large);
    assert!(large - small <= large);
    assert_eq!(small * small * small * small, Decimal::ZERO);
}

#[test]
fn zeros_of_any_scale_change_nothing() {
    let numbers = ["0", "1", "-.24253562503633297351890646211612", "1e300", "-1e-300"];
    for value in numbers.map(|text| text.parse::<Decimal>().unwrap()) {
        for scale in [-1000, -62, -39, -31, 0, 31, 39, 62, 1000] {
            let zero = Decimal::new(0, scale);
            assert_eq!(
                [zero + value, value + zero, value - zero, -(zero - value)],
                [value; 4],
                "{value} and 0e{scale}"
            );
            assert_eq!(
                zero.cmp(&value),
                0.cmp(&(value.to_f64().partial_cmp(&0.0).unwrap() as i32)),
                "{value} and 0e{scale}"
            );
        }
    }
}

#[test]
fn gives_the_nearest_floats() {
    let mut state = 1_u64;
    let mut random = || {
        state = state.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        state >> 20
    };
    for _ in 0..100_000 {
        // Exactly between two floats, and a trace beside that, which only an exact calculation sees.
        let low = f32::from_bits((random() as u32 % 0x2000_0000) + 0x3000_0000);
        let middle = Decimal::from_f64((f64::from(low) + f64::from(low.next_up())) / 2.0);
        let trace = Decimal::new(1, middle.scale().max(20) + 3);
        let long = Decimal::new(i128::from(random()) * i128::from(random()), (random() % 60) as i32 - 5);
        for number in [middle, middle + trace, middle - trace, long, -long] {
            assert_eq!(number.to_f32(), number.to_string().parse().unwrap(), "{number}");
            assert_eq!(number.to_f64(), number.to_string().parse().unwrap(), "{number}");
        }
        // The same for long floats. Those that are this large have a middle that is exact with 38 digits.
        let low = f64::from_bits((random() % (60 << 52)) + (1063 << 52));
        let middle = Decimal::from_f64(low) + Decimal::from_f64((low.next_up() - low) / 2.0);
        let trace = Decimal::new(1, 36 - low.log10() as i32);
        for number in [middle, middle + trace, middle - trace, -middle - trace] {
            assert_eq!(number.to_f64(), number.to_string().parse().unwrap(), "{number}");
        }
    }
}

#[test]
fn writes_every_digit() {
    let mut state = 1_u128;
    for at in 0..200_000 {
        state = state.wrapping_mul(0x2360_ED05_1FC6_5DA4_4385_DF64_9FCC_F645).wrapping_add(0x5851_F42D_4C95_7F2D);
        // All lengths, with and without zeros at the end.
        let digits = (state >> 1) as i128 / 10_i128.pow(at % 39);
        let digits = if at % 3 == 0 { digits / 1000 * 1000 } else { digits };
        let (mantissa, scale) = (if at % 2 == 0 { digits } else { -digits }, (at / 39 % 50) as i32 - 5);
        let all = format!("{digits}{}", "0".repeat(scale.min(0).unsigned_abs() as usize));
        let all = format!("{all:0>60}");
        let (whole, places) = all.split_at(all.len() - scale.max(0) as usize);
        let (whole, places) = (whole.trim_start_matches('0'), places.trim_end_matches('0'));
        let sign = if mantissa < 0 { "-" } else { "" };
        let expected = match (whole, places) {
            ("", "") => "0".to_owned(),
            (_, "") => format!("{sign}{whole}"),
            _ => format!("{sign}{whole}.{places}"),
        };
        assert_eq!(Decimal::new(mantissa, scale).to_string(), expected);
    }
}
