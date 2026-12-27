//! Backslash escapes and character references.
//!
//! Numeric references are complete. Of the named ones this knows HTML 4's,
//! which are the ones people write; another name stays as text.

/// Reads a reference at the start of `text`: what it stands for, and how
/// many bytes it takes.
pub fn reference(text: &str) -> Option<(String, usize)> {
    let end = text.bytes().take(34).position(|byte| byte == b';')?;
    let name = text[..end].strip_prefix('&')?;
    if let Some(number) = name.strip_prefix('#') {
        let (digits, radix, longest) = match number.strip_prefix(['x', 'X']) {
            Some(digits) => (digits, 16, 6),
            None => (number, 10, 7),
        };
        if digits.is_empty()
            || digits.len() > longest
            || !digits.chars().all(|digit| digit.is_digit(radix))
        {
            return None;
        }
        let code = u32::from_str_radix(digits, radix).ok()?;
        let character = match code {
            0 => char::REPLACEMENT_CHARACTER,
            code => char::from_u32(code).unwrap_or(char::REPLACEMENT_CHARACTER),
        };
        return Some((character.to_string(), end + 1));
    }
    let code = NAMED
        .iter()
        .find_map(|&(first, names)| {
            let offset = names.split(' ').position(|known| known == name)?;
            Some(first + offset as u32)
        })
        .or_else(|| {
            OTHERS
                .iter()
                .find_map(|&(known, code)| (known == name).then_some(code))
        })?;
    Some((char::from_u32(code)?.to_string(), end + 1))
}

/// `text` with its escapes and references resolved, as in destinations,
/// titles and info strings.
pub fn unescape(text: &str) -> String {
    let mut result = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find(['\\', '&']) {
        result.push_str(&rest[..at]);
        rest = &rest[at..];
        if rest.starts_with('\\') {
            match rest[1..].chars().next() {
                Some(next) if next.is_ascii_punctuation() => {
                    result.push(next);
                    rest = &rest[2..];
                }
                _ => {
                    result.push('\\');
                    rest = &rest[1..];
                }
            }
        } else if let Some((character, length)) = reference(rest) {
            result.push_str(&character);
            rest = &rest[length..];
        } else {
            result.push('&');
            rest = &rest[1..];
        }
    }
    result.push_str(rest);
    result
}

/// Runs of consecutive characters: the first one and their names.
const NAMED: &[(u32, &str)] = &[
    (
        0xa0,
        "nbsp iexcl cent pound curren yen brvbar sect uml copy ordf laquo not shy reg macr deg \
         plusmn sup2 sup3 acute micro para middot cedil sup1 ordm raquo frac14 frac12 frac34 \
         iquest Agrave Aacute Acirc Atilde Auml Aring AElig Ccedil Egrave Eacute Ecirc Euml \
         Igrave Iacute Icirc Iuml ETH Ntilde Ograve Oacute Ocirc Otilde Ouml times Oslash Ugrave \
         Uacute Ucirc Uuml Yacute THORN szlig agrave aacute acirc atilde auml aring aelig ccedil \
         egrave eacute ecirc euml igrave iacute icirc iuml eth ntilde ograve oacute ocirc otilde \
         ouml divide oslash ugrave uacute ucirc uuml yacute thorn yuml",
    ),
    (
        0x391,
        "Alpha Beta Gamma Delta Epsilon Zeta Eta Theta Iota Kappa Lambda Mu Nu Xi Omicron Pi Rho",
    ),
    (0x3a3, "Sigma Tau Upsilon Phi Chi Psi Omega"),
    (
        0x3b1,
        "alpha beta gamma delta epsilon zeta eta theta iota kappa lambda mu nu xi omicron pi rho \
         sigmaf sigma tau upsilon phi chi psi omega",
    ),
    (0x2190, "larr uarr rarr darr harr"),
    (0x21d0, "lArr uArr rArr dArr hArr"),
    (0x2660, "spades"),
];

const OTHERS: &[(&str, u32)] = &[
    ("amp", 0x26),
    ("lt", 0x3c),
    ("gt", 0x3e),
    ("quot", 0x22),
    ("apos", 0x27),
    ("AMP", 0x26),
    ("LT", 0x3c),
    ("GT", 0x3e),
    ("QUOT", 0x22),
    ("COPY", 0xa9),
    ("REG", 0xae),
    ("OElig", 0x152),
    ("oelig", 0x153),
    ("Scaron", 0x160),
    ("scaron", 0x161),
    ("Yuml", 0x178),
    ("fnof", 0x192),
    ("circ", 0x2c6),
    ("tilde", 0x2dc),
    ("thetasym", 0x3d1),
    ("upsih", 0x3d2),
    ("piv", 0x3d6),
    ("ensp", 0x2002),
    ("emsp", 0x2003),
    ("thinsp", 0x2009),
    ("zwnj", 0x200c),
    ("zwj", 0x200d),
    ("lrm", 0x200e),
    ("rlm", 0x200f),
    ("ndash", 0x2013),
    ("mdash", 0x2014),
    ("lsquo", 0x2018),
    ("rsquo", 0x2019),
    ("sbquo", 0x201a),
    ("ldquo", 0x201c),
    ("rdquo", 0x201d),
    ("bdquo", 0x201e),
    ("dagger", 0x2020),
    ("Dagger", 0x2021),
    ("bull", 0x2022),
    ("hellip", 0x2026),
    ("permil", 0x2030),
    ("prime", 0x2032),
    ("Prime", 0x2033),
    ("lsaquo", 0x2039),
    ("rsaquo", 0x203a),
    ("oline", 0x203e),
    ("frasl", 0x2044),
    ("euro", 0x20ac),
    ("image", 0x2111),
    ("weierp", 0x2118),
    ("real", 0x211c),
    ("trade", 0x2122),
    ("alefsym", 0x2135),
    ("crarr", 0x21b5),
    ("forall", 0x2200),
    ("part", 0x2202),
    ("exist", 0x2203),
    ("empty", 0x2205),
    ("nabla", 0x2207),
    ("isin", 0x2208),
    ("notin", 0x2209),
    ("ni", 0x220b),
    ("prod", 0x220f),
    ("sum", 0x2211),
    ("minus", 0x2212),
    ("lowast", 0x2217),
    ("radic", 0x221a),
    ("prop", 0x221d),
    ("infin", 0x221e),
    ("ang", 0x2220),
    ("and", 0x2227),
    ("or", 0x2228),
    ("cap", 0x2229),
    ("cup", 0x222a),
    ("int", 0x222b),
    ("there4", 0x2234),
    ("sim", 0x223c),
    ("cong", 0x2245),
    ("asymp", 0x2248),
    ("ne", 0x2260),
    ("equiv", 0x2261),
    ("le", 0x2264),
    ("ge", 0x2265),
    ("sub", 0x2282),
    ("sup", 0x2283),
    ("nsub", 0x2284),
    ("sube", 0x2286),
    ("supe", 0x2287),
    ("oplus", 0x2295),
    ("otimes", 0x2297),
    ("perp", 0x22a5),
    ("sdot", 0x22c5),
    ("lceil", 0x2308),
    ("rceil", 0x2309),
    ("lfloor", 0x230a),
    ("rfloor", 0x230b),
    ("lang", 0x27e8),
    ("rang", 0x27e9),
    ("loz", 0x25ca),
    ("clubs", 0x2663),
    ("hearts", 0x2665),
    ("diams", 0x2666),
    ("check", 0x2713),
    ("cross", 0x2717),
];
