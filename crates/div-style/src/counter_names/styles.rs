//! Counter styles (CSS Counter Styles Level 3): how a number becomes the text
//! of a list marker or of `counter()`.
//!
//! [`CounterStyles`] holds the `@counter-style` rules in force beside the
//! predefined styles of sections 6 and 7. The predefined ones are written here
//! as data: runs of digits by their first character, alphabets, and the
//! place-value systems of section 7.1 by their digits and their markers for
//! ten, hundred and thousand.
//!
//! The specification lets a browser write numbers above the ranges of its
//! tables. Which ones Chromium 147 writes, and how, is the group `styles` of
//! `tests/fidelity/fixtures/generated-lists-v1`.

use std::borrow::Cow;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::LazyLock;

use unicode_segmentation::UnicodeSegmentation;

use crate::css_tokens::{component_values, ComponentValue, Token};

/// The longest text made for a number, in characters. The specification asks
/// for at least 60 (section 2); a longer one is written in the fallback style.
const LONGEST: usize = 120;

type Text = Cow<'static, str>;

/// How the symbols stand for a number (section 3.1).
#[derive(Debug, Clone, PartialEq)]
enum System {
    Cyclic(Vec<Text>),
    /// The symbols, and the number the first one stands for.
    Fixed(i32, Vec<Text>),
    Symbolic(Vec<Text>),
    Alphabetic(Vec<Text>),
    Numeric(Vec<Text>),
    /// Weights with their symbols, the largest first.
    Additive(Vec<(u32, Text)>),
    /// An additive alphabet for the numbers below `base`. How often `base` is
    /// in the number stands before it in the same letters, with a mark.
    Marked {
        base: i64,
        letters: Vec<(u32, Text)>,
        mark: &'static str,
        /// Whether each letter has the mark, or only the last.
        each: bool,
    },
    /// Section 7.1.
    PlaceValue(&'static PlaceValue),
    /// Section 7.2.
    Ethiopic,
}

/// A system that names each digit's place, up to the thousands.
#[derive(Debug, PartialEq)]
struct PlaceValue {
    digits: [&'static str; 10],
    /// The markers for ten, hundred and thousand.
    places: [&'static str; 3],
    /// What a digit one before a marker does.
    one: One,
    /// Whether zeros between other digits are said, as one zero.
    zeros: bool,
    /// The markers for ten thousand and a hundred million, and what stands
    /// between the parts of the number they divide.
    myriads: Option<([&'static str; 2], &'static str)>,
}

#[derive(Debug, PartialEq)]
enum One {
    Kept,
    /// Left out before every marker, and at the end of a part of the number
    /// that has a marker of its own.
    Dropped,
    /// Left out in the numbers from ten to nineteen.
    DroppedInTeens,
}

/// A style with every descriptor settled.
#[derive(Debug, Clone, PartialEq)]
struct Style {
    system: System,
    negative: (Text, Text),
    prefix: Text,
    suffix: Text,
    /// `None` for `auto`.
    range: Option<Vec<(i32, i32)>>,
    pad: (u32, Text),
    fallback: Text,
}

impl Style {
    fn new(system: System) -> Self {
        Self {
            system,
            negative: ("-".into(), "".into()),
            prefix: "".into(),
            suffix: ". ".into(),
            range: None,
            pad: (0, "".into()),
            fallback: "decimal".into(),
        }
    }

    fn suffix(mut self, suffix: &'static str) -> Self {
        self.suffix = suffix.into();
        self
    }

    fn range(mut self, first: i32, last: i32) -> Self {
        self.range = Some(vec![(first, last)]);
        self
    }

    fn covers(&self, value: i32) -> bool {
        match (&self.range, &self.system) {
            (Some(ranges), _) => ranges
                .iter()
                .any(|(first, last)| (first..=last).contains(&&value)),
            (None, System::Alphabetic(_) | System::Symbolic(_) | System::Ethiopic) => value >= 1,
            (None, System::Additive(_)) => value >= 0,
            (None, _) => true,
        }
    }

    /// Whether a number below zero is written as its absolute value with a
    /// sign.
    fn has_sign(&self) -> bool {
        !matches!(self.system, System::Cyclic(_) | System::Fixed(..))
    }

    /// The number's text without prefix and suffix, or `None` when the
    /// fallback style has to write it (section 2).
    fn write(&self, value: i32) -> Option<String> {
        if !self.covers(value) {
            return None;
        }
        let signed = value < 0 && self.has_sign();
        let mut text = if signed {
            self.system.write(i64::from(value).abs())?
        } else {
            self.system.write(i64::from(value))?
        };
        let (width, pad) = &self.pad;
        if *width > 0 {
            let mut used = clusters(&text);
            if signed {
                used += clusters(&self.negative.0) + clusters(&self.negative.1);
            }
            let missing = (*width as usize).saturating_sub(used);
            if missing.saturating_mul(pad.chars().count()) > LONGEST {
                return None;
            }
            text.insert_str(0, &pad.repeat(missing));
        }
        if signed {
            text = format!("{}{text}{}", self.negative.0, self.negative.1);
        }
        (text.chars().count() <= LONGEST).then_some(text)
    }
}

fn clusters(text: &str) -> usize {
    text.graphemes(true).count()
}

impl System {
    fn write(&self, value: i64) -> Option<String> {
        match self {
            Self::Cyclic(symbols) => {
                let at = (value - 1).rem_euclid(symbols.len() as i64);
                Some(symbols[at as usize].to_string())
            }
            Self::Fixed(first, symbols) => {
                let at = usize::try_from(value - i64::from(*first)).ok()?;
                symbols.get(at).map(|symbol| symbol.to_string())
            }
            // These two have no zero (sections 3.1.3 and 3.1.4), whatever `range`
            // says.
            Self::Symbolic(_) | Self::Alphabetic(_) if value == 0 => None,
            Self::Symbolic(symbols) => {
                let count = symbols.len() as i64;
                let symbol = &symbols[usize::try_from((value - 1).rem_euclid(count)).ok()?];
                let times = usize::try_from((value + count - 1) / count).ok()?;
                (times <= LONGEST).then(|| symbol.repeat(times))
            }
            Self::Alphabetic(symbols) => {
                let count = symbols.len() as i64;
                let mut rest = value;
                let mut found = Vec::new();
                while rest > 0 {
                    rest -= 1;
                    found.push(&*symbols[(rest % count) as usize]);
                    rest /= count;
                }
                Some(found.iter().rev().copied().collect())
            }
            Self::Numeric(symbols) => {
                let count = symbols.len() as i64;
                let mut rest = value;
                let mut found = vec![&*symbols[(rest % count) as usize]];
                rest /= count;
                while rest > 0 {
                    found.push(&*symbols[(rest % count) as usize]);
                    rest /= count;
                }
                Some(found.iter().rev().copied().collect())
            }
            Self::Additive(symbols) => additive_text(symbols, value),
            Self::Marked {
                base,
                letters,
                mark,
                each,
            } => {
                if value < *base {
                    return additive_text(letters, value);
                }
                let mut text = String::new();
                for letter in additive_text(letters, value / base)?.chars() {
                    text.push(letter);
                    if *each {
                        text.push_str(mark);
                    }
                }
                if !each {
                    text.push_str(mark);
                }
                if value % base > 0 {
                    text.push_str(&additive_text(letters, value % base)?);
                }
                Some(text)
            }
            Self::PlaceValue(system) => system.write(value),
            Self::Ethiopic => Some(ethiopic(value)),
        }
    }
}

/// The additive system (section 3.1.6).
fn additive_text(symbols: &[(u32, Text)], value: i64) -> Option<String> {
    let mut rest = value;
    if rest == 0 {
        let (_, zero) = symbols.iter().find(|(weight, _)| *weight == 0)?;
        return Some(zero.to_string());
    }
    let mut text = String::new();
    for (weight, symbol) in symbols {
        let weight = i64::from(*weight);
        if weight == 0 || weight > rest {
            continue;
        }
        let times = usize::try_from(rest / weight).ok()?;
        if times > LONGEST {
            return None;
        }
        text.push_str(&symbol.repeat(times));
        rest %= weight;
    }
    (rest == 0).then_some(text)
}

impl PlaceValue {
    /// Sections 7.1.1 to 7.1.3 for 0 to 9999, and the same for each four
    /// digits of a larger number.
    fn write(&self, value: i64) -> Option<String> {
        if value == 0 {
            return Some(self.digits[0].to_owned());
        }
        if value <= 9999 {
            return Some(self.part(value, false));
        }
        let (markers, between) = self.myriads?;
        let mut text = String::new();
        for (marker, unit) in [(markers[1], 100_000_000), (markers[0], 10_000), ("", 1)] {
            let part = value / unit % 10_000;
            if part == 0 {
                continue;
            }
            if !text.is_empty() {
                text.push_str(between);
                if self.zeros && part < 1000 {
                    text.push_str(self.digits[0]);
                }
            }
            text.push_str(&self.part(part, unit > 1));
            text.push_str(marker);
        }
        Some(text)
    }

    /// The text for 1 to 9999; `marked` if a marker follows it.
    fn part(&self, value: i64, marked: bool) -> String {
        let mut text = String::new();
        let mut zero = false;
        for place in (0..4).rev() {
            let digit = (value / 10_i64.pow(place)) % 10;
            if digit == 0 {
                zero = !text.is_empty();
                continue;
            }
            if std::mem::take(&mut zero) && self.zeros {
                text.push_str(self.digits[0]);
            }
            let dropped = match self.one {
                One::Kept => false,
                One::Dropped => (place > 0 || marked) && digit == 1,
                One::DroppedInTeens => place == 1 && (10..20).contains(&value),
            };
            if !dropped {
                text.push_str(self.digits[digit as usize]);
            }
            if place > 0 {
                text.push_str(self.places[place as usize - 1]);
            }
        }
        text
    }
}

/// Section 7.2, for numbers from one: pairs of digits, with a separator for
/// a hundred after every odd pair and one for ten thousand after every even
/// pair but the last.
fn ethiopic(value: i64) -> String {
    let letter = |code: u32| char::from_u32(code).expect("an Ethiopic number sign");
    let mut pairs = Vec::new();
    let mut rest = value;
    while rest > 0 {
        pairs.push((rest % 100) as u32);
        rest /= 100;
    }
    if value == 1 {
        return letter(0x1369).to_string();
    }
    let mut text = String::new();
    for (index, &pair) in pairs.iter().enumerate().rev() {
        let odd = index % 2 == 1;
        let silent = pair == 1 && (odd || index + 1 == pairs.len());
        if !silent {
            if pair >= 10 {
                text.push(letter(0x1372 + pair / 10 - 1));
            }
            if pair % 10 > 0 {
                text.push(letter(0x1369 + pair % 10 - 1));
            }
        }
        if odd {
            if pair > 0 {
                text.push(letter(0x137B));
            }
        } else if index > 0 {
            text.push(letter(0x137C));
        }
    }
    text
}

const CHINESE_PLACES: [&str; 3] = ["十", "百", "千"];
const CHINESE_FORMAL_PLACES: [&str; 3] = ["拾", "佰", "仟"];
const KOREAN_FORMAL_PLACES: [&str; 3] = ["拾", "百", "仟"];
const TRADITIONAL_MYRIADS: [&str; 2] = ["萬", "億"];
const SIMPLIFIED_MYRIADS: [&str; 2] = ["万", "亿"];
const INFORMAL_DIGITS: [&str; 10] = ["零", "一", "二", "三", "四", "五", "六", "七", "八", "九"];

static SIMPLIFIED_INFORMAL: PlaceValue = PlaceValue {
    digits: INFORMAL_DIGITS,
    places: CHINESE_PLACES,
    one: One::DroppedInTeens,
    zeros: true,
    myriads: Some((SIMPLIFIED_MYRIADS, "")),
};
static TRADITIONAL_INFORMAL: PlaceValue = PlaceValue {
    digits: INFORMAL_DIGITS,
    places: CHINESE_PLACES,
    one: One::DroppedInTeens,
    zeros: true,
    myriads: Some((TRADITIONAL_MYRIADS, "")),
};
static SIMPLIFIED_FORMAL: PlaceValue = PlaceValue {
    digits: ["零", "壹", "贰", "叁", "肆", "伍", "陆", "柒", "捌", "玖"],
    places: CHINESE_FORMAL_PLACES,
    one: One::Kept,
    zeros: true,
    myriads: Some((SIMPLIFIED_MYRIADS, "")),
};
static TRADITIONAL_FORMAL: PlaceValue = PlaceValue {
    digits: ["零", "壹", "貳", "參", "肆", "伍", "陸", "柒", "捌", "玖"],
    places: CHINESE_FORMAL_PLACES,
    one: One::Kept,
    zeros: true,
    myriads: Some((TRADITIONAL_MYRIADS, "")),
};
static JAPANESE_INFORMAL: PlaceValue = PlaceValue {
    digits: ["〇", "一", "二", "三", "四", "五", "六", "七", "八", "九"],
    places: CHINESE_PLACES,
    one: One::Dropped,
    zeros: false,
    myriads: None,
};
static JAPANESE_FORMAL: PlaceValue = PlaceValue {
    digits: ["零", "壱", "弐", "参", "四", "伍", "六", "七", "八", "九"],
    places: ["拾", "百", "阡"],
    one: One::Kept,
    zeros: false,
    myriads: None,
};
static KOREAN_HANGUL_FORMAL: PlaceValue = PlaceValue {
    digits: ["영", "일", "이", "삼", "사", "오", "육", "칠", "팔", "구"],
    places: ["십", "백", "천"],
    one: One::Kept,
    zeros: false,
    myriads: Some((["만", "억"], " ")),
};
static KOREAN_HANJA_INFORMAL: PlaceValue = PlaceValue {
    digits: INFORMAL_DIGITS,
    places: CHINESE_PLACES,
    one: One::Dropped,
    zeros: false,
    myriads: Some((TRADITIONAL_MYRIADS, " ")),
};
static KOREAN_HANJA_FORMAL: PlaceValue = PlaceValue {
    digits: ["零", "壹", "貳", "參", "四", "五", "六", "七", "八", "九"],
    places: KOREAN_FORMAL_PLACES,
    one: One::Kept,
    zeros: false,
    myriads: Some((TRADITIONAL_MYRIADS, " ")),
};

const HIRAGANA: &str = "あいうえおかきくけこさしすせそたちつてとなにぬねのはひふへほまみむめもやゆよらりるれろわゐゑをん";
const HIRAGANA_IROHA: &str = "いろはにほへとちりぬるをわかよたれそつねならむうゐのおくやまけふこえてあさきゆめみしゑひもせす";
const EARTHLY_BRANCHES: &str = "子丑寅卯辰巳午未申酉戌亥";
const HEAVENLY_STEMS: &str = "甲乙丙丁戊己庚辛壬癸";
/// The Georgian letters for 1 to 9, 10 to 90, 100 to 900, 1000 to 9000 and
/// 10000.
const GEORGIAN: &str = "აბგდევზჱთიკლმნჲოპჟრსტჳფქღყშჩცძწჭხჴჯჰჵ";
/// The Hebrew letters for 1 to 9, 10 to 90 and 100 to 400.
const HEBREW: &str = "אבגדהוזחטיכלמנסעפצקרשת";

fn letters(text: &str) -> Vec<Text> {
    text.chars()
        .map(|letter| letter.to_string().into())
        .collect()
}

/// `count` characters from `first` on.
fn run(first: char, count: u32) -> Vec<Text> {
    (first as u32..first as u32 + count)
        .filter_map(char::from_u32)
        .map(|letter| letter.to_string().into())
        .collect()
}

/// The weight of the letter at `at` where nine letters stand for the ones,
/// the next nine for the tens and so on.
fn alphabet_weight(at: usize) -> u32 {
    (at as u32 % 9 + 1) * 10_u32.pow(at as u32 / 9)
}

fn weighted(symbols: Vec<Text>) -> Vec<(u32, Text)> {
    let weights = (0..symbols.len()).map(alphabet_weight);
    weights.zip(symbols).rev().collect()
}

fn hebrew() -> Vec<(u32, Text)> {
    let mut ones = weighted(letters(HEBREW));
    let small = ones.iter().position(|(weight, _)| *weight <= 10);
    let ones_and_ten = ones.split_off(small.unwrap_or(ones.len()));
    let mut all = ones;
    // Fifteen and sixteen are written with nine, not ten.
    let teens = ["יט", "יח", "יז", "טז", "טו"];
    all.extend(
        (15..20)
            .rev()
            .zip(teens)
            .map(|(weight, text)| (weight, text.into())),
    );
    all.extend(ones_and_ten);
    all.push((0, "אפס".into()));
    all
}

fn roman(upper: bool) -> Vec<(u32, Text)> {
    [
        (1000, "M"),
        (900, "CM"),
        (500, "D"),
        (400, "CD"),
        (100, "C"),
        (90, "XC"),
        (50, "L"),
        (40, "XL"),
        (10, "X"),
        (9, "IX"),
        (5, "V"),
        (4, "IV"),
        (1, "I"),
    ]
    .into_iter()
    .map(|(weight, text)| match upper {
        true => (weight, text.into()),
        false => (weight, text.to_lowercase().into()),
    })
    .collect()
}

fn katakana(hiragana: &str) -> Vec<Text> {
    // The two blocks have the same order, 0x60 apart.
    let shifted = hiragana.chars().map(|letter| letter as u32 + 0x60);
    shifted
        .filter_map(char::from_u32)
        .map(|letter| letter.to_string().into())
        .collect()
}

/// The styles of sections 6 and 7 by name.
static PREDEFINED: LazyLock<HashMap<&'static str, Style>> = LazyLock::new(|| {
    let cyclic = |symbol: &'static str| Style::new(System::Cyclic(vec![symbol.into()])).suffix(" ");
    let alphabetic = |symbols| Style::new(System::Alphabetic(symbols));
    let place = |system: &'static PlaceValue, negative: &'static str, suffix| {
        let mut style = Style::new(System::PlaceValue(system)).suffix(suffix);
        if system.myriads.is_none() {
            style = style.range(-9999, 9999);
        }
        style.negative.0 = negative.into();
        style.fallback = "cjk-decimal".into();
        style
    };
    let mut styles: HashMap<&'static str, Style> = HashMap::from([
        ("disc", cyclic("\u{2022}")),
        ("circle", cyclic("\u{25e6}")),
        // The mark that Chromium 147 names in the accessibility tree.
        ("square", cyclic("\u{25a0}")),
        ("disclosure-open", cyclic("\u{25be}")),
        ("disclosure-closed", cyclic("\u{25b8}")),
        ("lower-alpha", alphabetic(run('a', 26))),
        ("lower-latin", alphabetic(run('a', 26))),
        ("upper-alpha", alphabetic(run('A', 26))),
        ("upper-latin", alphabetic(run('A', 26))),
        // Without the final sigma.
        (
            "lower-greek",
            alphabetic(letters("αβγδεζηθικλμνξοπρστυφχψω")),
        ),
        ("hiragana", alphabetic(letters(HIRAGANA)).suffix("、")),
        (
            "hiragana-iroha",
            alphabetic(letters(HIRAGANA_IROHA)).suffix("、"),
        ),
        ("katakana", alphabetic(katakana(HIRAGANA)).suffix("、")),
        (
            "katakana-iroha",
            alphabetic(katakana(HIRAGANA_IROHA)).suffix("、"),
        ),
        (
            "lower-roman",
            Style::new(System::Additive(roman(false))).range(1, 3999),
        ),
        (
            "upper-roman",
            Style::new(System::Additive(roman(true))).range(1, 3999),
        ),
        (
            "georgian",
            Style::new(System::Additive(weighted(letters(GEORGIAN)))).range(1, 19999),
        ),
        (
            "hebrew",
            Style::new(System::Marked {
                base: 1000,
                letters: hebrew(),
                mark: "\u{5f3}",
                each: false,
            })
            .range(0, 999_999),
        ),
        (
            "ethiopic-numeric",
            Style::new(System::Ethiopic).suffix("/ ").range(1, i32::MAX),
        ),
        (
            "japanese-informal",
            place(&JAPANESE_INFORMAL, "マイナス", "、"),
        ),
        ("japanese-formal", place(&JAPANESE_FORMAL, "マイナス", "、")),
        (
            "korean-hangul-formal",
            place(&KOREAN_HANGUL_FORMAL, "마이너스 ", ", "),
        ),
        (
            "korean-hanja-informal",
            place(&KOREAN_HANJA_INFORMAL, "마이너스 ", ", "),
        ),
        (
            "korean-hanja-formal",
            place(&KOREAN_HANJA_FORMAL, "마이너스 ", ", "),
        ),
        (
            "simp-chinese-informal",
            place(&SIMPLIFIED_INFORMAL, "负", "、"),
        ),
        ("simp-chinese-formal", place(&SIMPLIFIED_FORMAL, "负", "、")),
        (
            "trad-chinese-informal",
            place(&TRADITIONAL_INFORMAL, "負", "、"),
        ),
        (
            "trad-chinese-formal",
            place(&TRADITIONAL_FORMAL, "負", "、"),
        ),
        ("cjk-ideographic", place(&TRADITIONAL_INFORMAL, "負", "、")),
    ]);
    for (names, first) in [
        (&["decimal", "decimal-leading-zero"][..], '0'),
        (&["arabic-indic"][..], '\u{660}'),
        (&["persian"][..], '\u{6f0}'),
        (&["devanagari"][..], '\u{966}'),
        (&["bengali"][..], '\u{9e6}'),
        (&["gurmukhi"][..], '\u{a66}'),
        (&["gujarati"][..], '\u{ae6}'),
        (&["oriya"][..], '\u{b66}'),
        (&["tamil"][..], '\u{be6}'),
        (&["telugu"][..], '\u{c66}'),
        (&["kannada"][..], '\u{ce6}'),
        (&["malayalam"][..], '\u{d66}'),
        (&["thai"][..], '\u{e50}'),
        (&["lao"][..], '\u{ed0}'),
        (&["tibetan"][..], '\u{f20}'),
        (&["myanmar"][..], '\u{1040}'),
        (&["khmer", "cambodian"][..], '\u{17e0}'),
        (&["mongolian"][..], '\u{1810}'),
    ] {
        for &name in names {
            styles.insert(name, Style::new(System::Numeric(run(first, 10))));
        }
    }
    if let Some(style) = styles.get_mut("decimal-leading-zero") {
        style.pad = (2, "0".into());
    }
    let cjk_digits = std::iter::once("〇").chain(INFORMAL_DIGITS[1..].iter().copied());
    styles.insert(
        "cjk-decimal",
        Style::new(System::Numeric(cjk_digits.map(Text::from).collect()))
            .suffix("、")
            .range(0, i32::MAX),
    );
    for (name, symbols) in [
        ("cjk-earthly-branch", EARTHLY_BRANCHES),
        ("cjk-heavenly-stem", HEAVENLY_STEMS),
    ] {
        let mut style = Style::new(System::Fixed(1, letters(symbols))).suffix("、");
        style.fallback = "cjk-decimal".into();
        styles.insert(name, style);
    }
    for (names, first) in [
        (&["armenian", "upper-armenian"][..], '\u{531}'),
        (&["lower-armenian"][..], '\u{561}'),
    ] {
        for &name in names {
            let symbols = weighted(run(first, 36));
            let system = System::Marked {
                base: 10_000,
                letters: symbols,
                mark: "\u{302}",
                each: true,
            };
            styles.insert(name, Style::new(system).range(1, 99_999_999));
        }
    }
    styles
});

/// The predefined style a name stands for, in its own spelling. The names are
/// ASCII case-insensitive (section 2).
pub(crate) fn predefined_name(name: &str) -> Option<&'static str> {
    let name = name.to_ascii_lowercase();
    PREDEFINED
        .get_key_value(name.as_str())
        .map(|(name, _)| *name)
}

/// An `@counter-style` rule (section 3).
#[derive(Debug, Clone, PartialEq)]
pub struct CounterStyleRule {
    name: String,
    system: Option<SystemName>,
    symbols: Option<Vec<String>>,
    additive: Option<Vec<(u32, String)>>,
    negative: Option<(String, String)>,
    prefix: Option<String>,
    suffix: Option<String>,
    /// `Some(None)` for `auto`.
    range: Option<Option<Vec<(i32, i32)>>>,
    pad: Option<(u32, String)>,
    fallback: Option<String>,
    /// The prelude and the descriptors that were set, for `stylesheet!`.
    source: (String, Vec<(String, String)>),
}

#[derive(Debug, Clone, PartialEq)]
enum SystemName {
    Cyclic,
    Fixed(i32),
    Symbolic,
    Alphabetic,
    Numeric,
    Additive,
    Extends(String),
}

impl CounterStyleRule {
    /// A rule from its prelude. The words `none` and `decimal` and the styles
    /// that are drawn as shapes cannot be defined.
    pub fn new(prelude: &str) -> Result<Self, String> {
        let values = component_values(prelude);
        let name = match significant(&values).as_slice() {
            [value] => value.ident().and_then(style_name),
            _ => None,
        };
        let fixed = [
            "decimal",
            "disc",
            "square",
            "circle",
            "disclosure-open",
            "disclosure-closed",
        ];
        let name = name
            .filter(|name| !fixed.contains(&name.as_str()))
            .ok_or_else(|| format!("`{}` cannot name a counter style", prelude.trim()))?;
        Ok(Self {
            name,
            system: None,
            symbols: None,
            additive: None,
            negative: None,
            prefix: None,
            suffix: None,
            range: None,
            pad: None,
            fallback: None,
            source: (prelude.trim().to_owned(), Vec::new()),
        })
    }

    /// A rule from its prelude and its descriptors, each with its name.
    pub fn from_descriptors(prelude: &str, descriptors: &[(&str, &str)]) -> Result<Self, String> {
        let mut rule = Self::new(prelude)?;
        for (name, value) in descriptors {
            rule.set_descriptor(name, value)?;
        }
        rule.check()?;
        Ok(rule)
    }

    /// What [`CounterStyleRule::from_descriptors`] makes the same rule from.
    pub fn source(&self) -> (&str, &[(String, String)]) {
        (&self.source.0, &self.source.1)
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    /// Set one descriptor from its text. On an error the rule is unchanged.
    pub fn set_descriptor(&mut self, name: &str, value: &str) -> Result<(), String> {
        let name = name.trim().to_ascii_lowercase();
        let values = component_values(value);
        let parts = significant(&values);
        let invalid = || {
            format!(
                "`{}` is not valid for `{name}` in `@counter-style`",
                value.trim()
            )
        };
        match name.as_str() {
            "system" => self.system = Some(system(&parts).ok_or_else(invalid)?),
            "symbols" => {
                let symbols: Option<Vec<String>> = parts.iter().copied().map(symbol).collect();
                let symbols = symbols.filter(|symbols| !symbols.is_empty());
                self.symbols = Some(symbols.ok_or_else(invalid)?);
            }
            "additive-symbols" => {
                self.additive = Some(additive(&values).ok_or_else(invalid)?);
            }
            "negative" => {
                self.negative = Some(match parts.as_slice() {
                    [before] => (symbol(before).ok_or_else(invalid)?, String::new()),
                    [before, after] => (
                        symbol(before).ok_or_else(invalid)?,
                        symbol(after).ok_or_else(invalid)?,
                    ),
                    _ => return Err(invalid()),
                });
            }
            "prefix" | "suffix" => {
                let [part] = parts.as_slice() else {
                    return Err(invalid());
                };
                let text = Some(symbol(part).ok_or_else(invalid)?);
                match name.as_str() {
                    "prefix" => self.prefix = text,
                    _ => self.suffix = text,
                }
            }
            "range" => self.range = Some(ranges(&values).ok_or_else(invalid)?),
            "pad" => self.pad = Some(weight_and_symbol(&parts).ok_or_else(invalid)?),
            "fallback" => {
                let [part] = parts.as_slice() else {
                    return Err(invalid());
                };
                self.fallback = Some(part.ident().and_then(style_name).ok_or_else(invalid)?);
            }
            // How a screen reader says the marker. Div gives it the text.
            "speak-as" => {}
            _ => return Err(format!("`@counter-style` has no descriptor `{name}`")),
        }
        self.source.1.push((name, value.to_owned()));
        Ok(())
    }

    /// Whether the rule defines a style: its system has the symbols it needs
    /// (sections 3.1 and 3.8).
    pub fn check(&self) -> Result<(), String> {
        let count = self.symbols.as_ref().map_or(0, Vec::len);
        let problem = match self.system.as_ref().unwrap_or(&SystemName::Symbolic) {
            SystemName::Extends(_) if self.symbols.is_some() || self.additive.is_some() => {
                "that extends another one has no symbols of its own"
            }
            SystemName::Extends(_) => return Ok(()),
            SystemName::Additive if self.additive.is_none() => "needs `additive-symbols`",
            SystemName::Alphabetic | SystemName::Numeric if count < 2 => {
                "of this system needs two `symbols`"
            }
            SystemName::Cyclic | SystemName::Fixed(_) | SystemName::Symbolic if count < 1 => {
                "needs `symbols`"
            }
            _ => return Ok(()),
        };
        Err(format!("the counter style `{}` {problem}", self.name))
    }

    /// The rule's style; `base` is the one it extends.
    fn settle(&self, base: Option<Style>) -> Style {
        let symbols = || -> Vec<Text> {
            let symbols = self.symbols.iter().flatten();
            symbols.map(|symbol| symbol.clone().into()).collect()
        };
        let mut style = match self.system.as_ref().unwrap_or(&SystemName::Symbolic) {
            SystemName::Cyclic => Style::new(System::Cyclic(symbols())),
            SystemName::Fixed(first) => Style::new(System::Fixed(*first, symbols())),
            SystemName::Symbolic => Style::new(System::Symbolic(symbols())),
            SystemName::Alphabetic => Style::new(System::Alphabetic(symbols())),
            SystemName::Numeric => Style::new(System::Numeric(symbols())),
            SystemName::Additive => {
                let symbols = self.additive.iter().flatten();
                Style::new(System::Additive(
                    symbols
                        .map(|(weight, symbol)| (*weight, symbol.clone().into()))
                        .collect(),
                ))
            }
            SystemName::Extends(_) => base.unwrap_or_else(|| PREDEFINED["decimal"].clone()),
        };
        if let Some((before, after)) = &self.negative {
            style.negative = (before.clone().into(), after.clone().into());
        }
        if let Some(prefix) = &self.prefix {
            style.prefix = prefix.clone().into();
        }
        if let Some(suffix) = &self.suffix {
            style.suffix = suffix.clone().into();
        }
        if let Some(range) = &self.range {
            style.range.clone_from(range);
        }
        if let Some((width, symbol)) = &self.pad {
            style.pad = (*width, symbol.clone().into());
        }
        if let Some(fallback) = &self.fallback {
            style.fallback = fallback.clone().into();
        }
        style
    }
}

fn significant(values: &[ComponentValue]) -> Vec<&ComponentValue> {
    values
        .iter()
        .filter(|value| !value.is_whitespace())
        .collect()
}

/// A `<counter-style-name>`: any name but `none` and the words every property
/// takes. A predefined name gets its own spelling.
fn style_name(name: &str) -> Option<String> {
    let reserved = [
        "none",
        "initial",
        "inherit",
        "unset",
        "revert",
        "revert-layer",
        "default",
    ];
    if reserved.iter().any(|word| name.eq_ignore_ascii_case(word)) {
        return None;
    }
    Some(predefined_name(name).unwrap_or(name).to_owned())
}

/// A `<symbol>`: a string or an identifier.
fn symbol(value: &ComponentValue) -> Option<String> {
    match value {
        ComponentValue::Token(Token::String(text) | Token::Ident(text)) => Some(text.clone()),
        _ => None,
    }
}

fn integer(value: &ComponentValue) -> Option<i32> {
    match value {
        ComponentValue::Token(Token::Number {
            value,
            integer: true,
        }) => Some(value.clamp(f64::from(i32::MIN), f64::from(i32::MAX)) as i32),
        _ => None,
    }
}

fn system(parts: &[&ComponentValue]) -> Option<SystemName> {
    let (name, rest) = parts.split_first()?;
    let name = name.ident()?.to_ascii_lowercase();
    match (name.as_str(), rest) {
        ("cyclic", []) => Some(SystemName::Cyclic),
        ("symbolic", []) => Some(SystemName::Symbolic),
        ("alphabetic", []) => Some(SystemName::Alphabetic),
        ("numeric", []) => Some(SystemName::Numeric),
        ("additive", []) => Some(SystemName::Additive),
        ("fixed", []) => Some(SystemName::Fixed(1)),
        ("fixed", [first]) => integer(first).map(SystemName::Fixed),
        ("extends", [name]) => name.ident().and_then(style_name).map(SystemName::Extends),
        _ => None,
    }
}

/// `<integer [0,∞]> && <symbol>`
fn weight_and_symbol(parts: &[&ComponentValue]) -> Option<(u32, String)> {
    let [first, second] = parts else { return None };
    let (weight, text) = match integer(first) {
        Some(weight) => (weight, symbol(second)?),
        None => (integer(second)?, symbol(first)?),
    };
    Some((u32::try_from(weight).ok()?, text))
}

/// Weights with their symbols, each weight smaller than the one before it.
fn additive(values: &[ComponentValue]) -> Option<Vec<(u32, String)>> {
    let symbols: Vec<(u32, String)> = values
        .split(|value| matches!(value, ComponentValue::Token(Token::Comma)))
        .map(|values| weight_and_symbol(&significant(values)))
        .collect::<Option<_>>()?;
    let falling = symbols.windows(2).all(|pair| pair[0].0 > pair[1].0);
    falling.then_some(symbols)
}

/// `auto`, or pairs of bounds. One pair with its bounds in the wrong order
/// makes the descriptor invalid.
fn ranges(values: &[ComponentValue]) -> Option<Option<Vec<(i32, i32)>>> {
    if let [value] = significant(values).as_slice() {
        let auto = value.ident()?.eq_ignore_ascii_case("auto");
        return auto.then_some(None);
    }
    let bound = |value: &ComponentValue, infinite: i32| match value.ident() {
        Some(word) => word.eq_ignore_ascii_case("infinite").then_some(infinite),
        None => integer(value),
    };
    values
        .split(|value| matches!(value, ComponentValue::Token(Token::Comma)))
        .map(|values| match significant(values).as_slice() {
            [first, last] => {
                let pair = (bound(first, i32::MIN)?, bound(last, i32::MAX)?);
                (pair.0 <= pair.1).then_some(pair)
            }
            _ => None,
        })
        .collect::<Option<Vec<_>>>()
        .map(Some)
}

/// The counter styles in force: the predefined ones, and those that
/// `@counter-style` rules define.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct CounterStyles {
    authored: BTreeMap<String, Style>,
}

impl CounterStyles {
    /// The styles of the rules in cascade order: the last one of a name
    /// counts.
    pub fn new<'a>(rules: impl IntoIterator<Item = &'a CounterStyleRule>) -> Self {
        let rules: HashMap<&str, &CounterStyleRule> = rules
            .into_iter()
            .map(|rule| (rule.name.as_str(), rule))
            .collect();
        let mut authored = BTreeMap::new();
        for rule in rules.values() {
            settle(rule, &rules, &mut authored);
        }
        Self { authored }
    }

    fn get(&self, name: &str) -> &Style {
        self.authored
            .get(name)
            .or_else(|| PREDEFINED.get(name))
            .unwrap_or_else(|| &PREDEFINED["decimal"])
    }

    /// Whether an `@counter-style` rule defines `name`.
    pub fn is_authored(&self, name: &str) -> bool {
        self.authored.contains_key(name)
    }

    /// `value` in the style `name`, as `counter()` shows it (section 2). A
    /// style nobody defined counts as `decimal`.
    pub fn representation(&self, name: &str, value: i32) -> String {
        // The one that most lists have. No rule can define it.
        if name == "decimal" {
            return value.to_string();
        }
        let mut seen = HashSet::new();
        let mut name = name;
        while seen.insert(name) {
            let style = self.get(name);
            if let Some(text) = style.write(value) {
                return text;
            }
            name = &style.fallback;
        }
        // The fallbacks form a circle (section 3.7).
        value.to_string()
    }

    /// The text of a list marker: prefix and suffix are those of the style
    /// `name`, also when a fallback style writes the number.
    pub fn marker(&self, name: &str, value: i32) -> String {
        let style = self.get(name);
        let number = self.representation(name, value);
        format!("{}{number}{}", style.prefix, style.suffix)
    }
}

/// Put the style of `rule` in `done`, and those it extends. Rules that extend
/// each other in a circle extend `decimal` (section 3.1.7).
fn settle(
    rule: &CounterStyleRule,
    rules: &HashMap<&str, &CounterStyleRule>,
    done: &mut BTreeMap<String, Style>,
) {
    let mut chain: Vec<&CounterStyleRule> = Vec::new();
    let mut places: HashMap<&str, usize> = HashMap::new();
    let mut next = Some(rule);
    let mut base = None;
    while let Some(rule) = next {
        if let Some(style) = done.get(&rule.name) {
            base = Some(style.clone());
            break;
        }
        if let Some(&start) = places.get(rule.name.as_str()) {
            // Each rule of the circle stands on `decimal` by itself.
            for rule in chain.drain(start..) {
                done.insert(rule.name.clone(), rule.settle(None));
            }
            base = done.get(&rule.name).cloned();
            break;
        }
        places.insert(&rule.name, chain.len());
        chain.push(rule);
        next = match &rule.system {
            Some(SystemName::Extends(name)) => {
                let extended = rules.get(name.as_str()).copied();
                if extended.is_none() {
                    base = PREDEFINED.get(name.as_str()).cloned();
                }
                extended
            }
            _ => None,
        };
    }
    for rule in chain.into_iter().rev() {
        let style = rule.settle(base);
        done.insert(rule.name.clone(), style.clone());
        base = Some(style);
    }
}

#[cfg(test)]
#[path = "styles_tests.rs"]
mod tests;
