"""Font family names measured by the text-control natural-size capture.

The list is the union, in this order and without duplicates, of:

- `CSS_GENERICS`: the CSS Fonts 4 generic family keywords; the capture
  also measures each keyword quoted (`"serif"`), which CSS treats as a
  family name, not as the generic;
- `WINDOWS_PUBLISHED`: Microsoft's published Windows font lists
  (learn.microsoft.com/typography/fonts/windows_11_font_list and
  windows_10_font_list, read 2026-12-28), desktop fonts and the
  Feature-on-Demand supplemental fonts;
- `MACOS_PUBLISHED`: Apple's published list of fonts included with macOS
  Sequoia (support.apple.com/en-us/120414, read 2026-12-28), both its
  "installed or downloadable" and its "document-support" sections, each
  entry reduced to its family name where that was unambiguous;
- `LINUX_SYSTEM`: `fc-list : family` on the Linux recording system for
  font files under /usr/share/fonts (packages fonts-dejavu-core,
  fonts-dejavu-mono and fonts-ubuntu);
- at capture time, `system_font_names()` on the recording system (source
  `recording-system`): on Windows the family names (OpenType `name` IDs 1
  and 16, Windows platform, en-US) of every font file in the system font
  folder `%WINDIR%\\Fonts`, and the families of the bitmap fonts named in
  `HKLM\\SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion\\Fonts` (for
  example "MS Sans Serif 8,10,12,14,18,24" gives "MS Sans Serif"); on Linux
  `fc-list` for files under /usr/share/fonts.
"""

from __future__ import annotations

import os
from pathlib import Path
import platform
import struct
import subprocess

CSS_GENERICS = [
    "serif", "sans-serif", "monospace", "cursive", "fantasy", "system-ui", "ui-serif",
    "ui-sans-serif", "ui-monospace", "ui-rounded", "math", "emoji", "fangsong",
]

WINDOWS_PUBLISHED = [
    # Desktop fonts (Windows 11 list; the Windows 10 list is the same less the
    # four names marked "Windows 11 only" below).
    "Arial", "Arial Black", "Bahnschrift", "Calibri", "Cambria", "Cambria Math", "Candara",
    "Cascadia Code",  # Windows 11 only
    "Cascadia Mono",  # Windows 11 only
    "Comic Sans MS", "Consolas", "Constantia", "Corbel", "Courier New", "Ebrima",
    "Franklin Gothic Medium", "Gabriola", "Gadugi", "Georgia", "HoloLens MDL2 Assets", "Impact",
    "Ink Free", "Javanese Text", "Leelawadee UI", "Lucida Console", "Lucida Sans Unicode",
    "Malgun Gothic", "Marlett", "Microsoft Himalaya", "Microsoft JhengHei",
    "Microsoft New Tai Lue", "Microsoft PhagsPa", "Microsoft Sans Serif", "Microsoft Tai Le",
    "Microsoft YaHei", "Microsoft Yi Baiti", "MingLiU-ExtB", "Mongolian Baiti", "MS Gothic",
    "MV Boli", "Myanmar Text", "Nirmala UI", "Palatino Linotype",
    "Segoe Fluent Icons",  # Windows 11 only
    "Segoe MDL2 Assets", "Segoe Print", "Segoe Script", "Segoe UI", "Segoe UI Emoji",
    "Segoe UI Historic", "Segoe UI Symbol",
    "Segoe UI Variable",  # Windows 11 only
    "SimSun", "Sitka", "Sylfaen", "Symbol", "Tahoma", "Times New Roman", "Trebuchet MS",
    "Verdana", "Webdings", "Wingdings", "Yu Gothic",
    # Feature-on-Demand supplemental fonts, by the page's section.
    # Arabic
    "Aldhabi", "Andalus", "Arabic Typesetting", "Microsoft Uighur", "Sakkal Majalla",
    "Simplified Arabic", "Traditional Arabic", "Urdu Typesetting",
    # Bangla, Canadian Aboriginal Syllabics, Cherokee
    "Shonar Bangla", "Vrinda", "Euphemia", "Plantagenet Cherokee",
    # Devanagari, Ethiopic, Gujarati, Gurmukhi
    "Aparajita", "Kokila", "Mangal", "Sanskrit Text", "Utsaah", "Nyala", "Shruti", "Raavi",
    # Chinese (Simplified), Chinese (Traditional)
    "DengXian", "FangSong", "KaiTi", "SimHei", "DFKai-SB", "MingLiU",
    # Hebrew
    "Aharoni Bold", "David", "FrankRuehl", "Gisha", "Levenim MT", "Miriam", "Narkisim", "Rod",
    # Japanese
    "BIZ UDGothic", "BIZ UDMincho Medium", "Meiryo", "MS Mincho", "UD Digi Kyokasho",
    "Yu Mincho",
    # Kannada, Khmer, Korean, Lao, Malayalam, Odia
    "Tunga", "DaunPenh", "Khmer UI", "MoolBoran", "Batang", "Dotum", "Gulim", "Gungsuh",
    "DokChampa", "Lao UI", "Kartika", "Kalinga",
    # Pan-European
    "Arial Nova", "Georgia Pro", "Gill Sans Nova", "Neue Haas Grotesk Text Pro",
    "Rockwell Nova", "Verdana Pro",
    # Sinhala, Syriac, Tamil, Telugu
    "Iskoola Pota", "Estrangelo Edessa", "Latha", "Vijaya", "Gautami", "Vani",
    # Thai
    "Angsana New", "AngsanaUPC", "Browallia New", "BrowalliaUPC", "Cordia New", "CordiaUPC",
    "DilleniaUPC", "EucrosiaUPC", "FreesiaUPC", "IrisUPC", "JasmineUPC", "KodchiangUPC",
    "Leelawadee", "LilyUPC",
]

MACOS_PUBLISHED = [
    # Installed or downloadable fonts.
    "Academy Engraved LET Plain", "Adelle Sans Devanagari", "AkayaKanadaka", "AkayaTelivigala",
    "Al Bayan", "Al Nile", "Al Tarikh", "American Typewriter", "American Typewriter Condensed",
    "Andale Mono", "Annai MN", "Apple Braille", "Apple Braille Outline 6 Dot",
    "Apple Braille Outline 8 Dot", "Apple Braille Pinpoint 6 Dot", "Apple Braille Pinpoint 8 Dot",
    "Apple Chancery", "Apple Color Emoji", "Apple LiGothic", "Apple LiSung", "Apple SD Gothic Neo",
    "Apple Symbols", "AppleGothic", "AppleMyungjo", "Arial", "Arial Black", "Arial Hebrew",
    "Arial Hebrew Scholar", "Arial Narrow", "Arial Rounded MT", "Arial Unicode MS", "Arima Koshi",
    "Arima Madurai", "Avenir", "Avenir Next", "Avenir Next Condensed", "Ayuthaya", "Baghdad",
    "Bai Jamjuree", "Baloo 2", "Baloo Bhai 2", "Baloo Bhaijaan", "Baloo Bhaina 2",
    "Baloo Chettan 2", "Baloo Da 2", "Baloo Paaji 2", "Baloo Tamma 2", "Baloo Tammudu 2",
    "Baloo Thambi 2", "Bangla MN", "Bangla Sangam MN", "Baoli SC", "Baoli TC", "Baskerville",
    "Beirut", "BiauKaiHK", "BiauKaiTC", "Big Caslon", "BIZ UDGothic", "BIZ UDMincho",
    "BM DoHyeon OTF", "BM HANNA 11yrs old OTF", "BM HANNA Air OTF", "BM HANNA Pro OTF",
    "BM JUA OTF", "BM KIRANGHAERANG OTF", "BM YEONSUNG OTF", "Bodoni 72", "Bodoni 72 Oldstyle",
    "Bodoni 72 Smallcaps", "Bodoni Ornaments", "Bradley Hand", "Brill Italic", "Brill Roman",
    "Brush Script MT", "Cambay Devanagari", "Canela", "Canela Deck", "Canela Text", "Catamaran",
    "Chakra Petch", "Chalkboard", "Chalkboard SE", "Chalkduster", "Charm", "Charmonman",
    "Charter", "Cochin", "Comic Sans MS", "Copperplate", "Corsiva Hebrew", "Courier New",
    "Damascus", "Dash Practice", "Dash", "DecoType Naskh", "Devanagari MT",
    "Devanagari Sangam MN", "DFKaiShu-SB-Estd-BF", "Didot", "DIN Alternate", "DIN Condensed",
    "Diwan Kufi", "Diwan Thuluth", "Domaine Display", "Euphemia UCAS", "Fahkwang", "Farah",
    "Farisi", "Founders Grotesk", "Founders Grotesk Condensed", "Founders Grotesk Text",
    "Futura", "Futura Condensed", "Galvji", "GB18030 Bitmap", "Geeza Pro", "Geneva", "Georgia",
    "Gill Sans", "Gotu", "Grantha Sangam MN", "Graphik", "Graphik Compact", "Gujarati MT",
    "Gujarati Sangam MN", "GungSeo", "Gurmukhi MN", "Gurmukhi MT", "Gurmukhi Sangam MN",
    "Hannotate SC", "Hannotate TC", "HanziPen SC", "HanziPen TC", "HeadLineA", "Hei",
    "Heiti SC", "Heiti TC", "Helvetica", "Helvetica Neue", "Helvetica Neue Condensed",
    "Herculanum", "Hiragino Maru Gothic ProN", "Hiragino Mincho ProN", "Hiragino Sans CNS",
    "Hiragino Sans GB", "Hiragino Sans TC", "Hiragino Sans", "Hoefler Text",
    "Hoefler Text Ornaments", "Hubballi", "Impact", "InaiMathi", "ITF Devanagari",
    "ITF Devanagari Marathi", "Jaini", "Jaini Purva", "K2D", "Kai", "Kailasa", "Kaiti SC",
    "Kaiti TC", "Kannada MN", "Kannada Sangam MN", "Katari", "Kavivanar", "Kefa", "Khmer MN",
    "Khmer Sangam MN", "Kigelia Arabic", "Kigelia", "Klee", "Kodchasan", "Kohinoor Bangla",
    "Kohinoor Devanagari", "Kohinoor Gujarati", "Kohinoor Telugu", "KoHo", "Kokonor", "Krub",
    "Krungthep", "KufiStandardGK", "Lahore Gurmukhi", "Lantinghei SC", "Lantinghei TC",
    "Lao MN", "Lao Sangam MN", "Lava Devanagari", "Lava Kannada", "Lava Telugu", "Libian SC",
    "Libian TC", "LiHei Pro", "LingWai SC", "LingWai TC", "LiSong Pro", "Lucida Grande",
    "Luminari", "Maku", "Malayalam MN", "Malayalam Sangam MN", "Mali", "Marker Felt",
    "Marker Felt Wide", "Menlo", "Microsoft Sans Serif", "Mishafi Gold", "Mishafi", "Modak",
    "Monaco", "Mshtakan", "Mukta", "Mukta Malar", "Mukta Vaani", "MuktaMahee", "Muna",
    "Myanmar MN", "Myanmar Sangam MN", "Myriad Arabic", "Nadeem", "Nanum Brush Script",
    "Nanum Pen Script", "NanumGothic", "NanumMyeongjo", "New Peninim MT", "Niramit",
    "Nom Na Tong", "Noteworthy", "Noto Nastaliq Urdu", "Noto Sans Batak", "Noto Sans Kannada",
    "Noto Sans Myanmar", "Noto Sans NKo", "Noto Sans Oriya", "Noto Sans Syriac Regular",
    "Noto Sans Tagalog", "Noto Serif Kannada", "Noto Serif Myanmar",
    "November Bangla Traditional Regular", "October Compressed Devanagari",
    "October Compressed Gujarati", "October Compressed Gurmukhi", "October Compressed Kannada",
    "October Compressed Meetei Mayek", "October Compressed Odia", "October Compressed Ol Chiki",
    "October Compressed Tamil", "October Compressed Telugu", "October Condensed Devanagari",
    "October Condensed Gujarati", "October Condensed Gurmukhi", "October Condensed Kannada",
    "October Condensed Meetei Mayek", "October Condensed Odia", "October Condensed Ol Chiki",
    "October Condensed Tamil", "October Condensed Telugu", "October Devanagari",
    "October Gujarati", "October Gurmukhi", "October Kannada", "October Meetei Mayek",
    "October Odia", "October Ol Chiki", "October Tamil", "October Telugu", "Optima",
    "Oriya MN", "Oriya Sangam MN", "Osaka", "Osaka-Mono", "Padyakke Expanded One", "Palatino",
    "Papyrus", "Papyrus Condensed", "Party LET Plain", "PCMyungjo", "Phosphate Inline",
    "Phosphate Solid", "PilGi", "PingFang HK", "PingFang MO", "PingFang SC", "PingFang TC",
    "Plantagenet Cherokee", "Produkt", "Proxima Nova", "PSL Ornanong Pro", "PT Mono", "PT Sans",
    "PT Sans Caption", "PT Sans Narrow", "PT Serif", "PT Serif Caption", "Publico Headline",
    "Publico Text", "Quotes Caps", "Quotes Script", "Raanana", "Rockwell", "Sama Devanagari",
    "Sama Gujarati", "Sama Gurmukhi", "Sama Kannada", "Sama Malayalam", "Sama Tamil", "Sana",
    "Sarabun", "Sathu", "Sauber Script", "Savoye LET Plain", "Shobhika", "Shree Devanagari 714",
    "SignPainter-HouseScript", "Silom", "SimSong", "Sinhala MN", "Sinhala Sangam MN", "Skia",
    "Skia Condensed", "Skia Extended", "Snell Roundhand", "Songti SC", "Songti TC", "Spot Mono",
    "Srisakdi", "STFangsong", "STHeiti", "STIX Two Math", "STIX Two Text", "STKaiti", "STSong",
    "STXihei", "Sukhumvit Set", "Symbol", "Tahoma", "Tamil MN", "Tamil Sangam MN", "Telugu MN",
    "Telugu Sangam MN", "Thonburi", "Times New Roman", "Tiro Bangla", "Tiro Devanagari Hindi",
    "Tiro Devanagari Marathi", "Tiro Devanagari Sanskrit", "Tiro Gurmukhi", "Tiro Kannada",
    "Tiro Tamil", "Tiro Telugu", "Toppan Bunkyu Gothic", "Toppan Bunkyu Midashi Gothic",
    "Toppan Bunkyu Midashi Mincho", "Toppan Bunkyu Mincho", "Trattatello", "Trebuchet MS",
    "Tsukushi A Round Gothic", "Tsukushi B Round Gothic", "Verdana", "Waseem", "Wawati SC",
    "Wawati TC", "Webdings", "Weibei SC", "Weibei TC", "Wingdings", "Wingdings 2", "Wingdings 3",
    "Xingkai SC", "Xingkai TC", "Yuanti SC", "Yuanti TC", "YuGothic", "YuKyokasho",
    "YuKyokasho Yoko", "YuMincho +36p Kana", "YuMincho", "Yuppy SC", "Yuppy TC", "Zapf Dingbats",
    "Zapfino",
    # Document-support fonts.
    "Al Firat", "Al Khalil", "Al Rafidain Al Fanni", "Al Rafidain", "Algiers", "Asphalt",
    "Athelas", "Balega", "Bank Gothic", "Basra", "Bebas Neue", "Blackmoor LET Plain",
    "BlairMdITC TT", "Book Antiqua", "Bookman Old Style", "Bordeaux Roman Bold LET Plain",
    "Braganza", "Capitals", "Carlito", "Century Gothic", "Century Schoolbook", "Charcoal CY",
    "Courier", "Dear Joe Four", "Dear Joe Four Small", "Dijla", "Druk", "Druk Text", "Druk Wide",
    "Fakt Slab Stencil Pro", "Forgotten Futurist", "Forgotten Futurist Shadow", "Garamond",
    "Geneva CY", "Helvetica CY", "Hiragino Kaku Gothic Pro", "Hiragino Kaku Gothic ProN",
    "Hiragino Kaku Gothic Std", "Hiragino Kaku Gothic StdN", "Hiragino Maru Gothic Pro",
    "Hiragino Mincho Pro", "Hopper Script", "Iowan Old Style", "Jazz LET Plain",
    "Journal Sans New Inline", "Koufi Abjadi", "Laimoon", "Marion", "Mona Lisa Solid ITC TT",
    "Nisan", "Noto Sans Adlam", "Noto Sans Armenian", "Noto Sans Avestan", "Noto Sans Bamum",
    "Noto Sans Bassa Vah", "Noto Sans Bhaiksuki", "Noto Sans Brahmi", "Noto Sans Buginese",
    "Noto Sans Buhid", "Noto Sans Canadian Aboriginal", "Noto Sans Carian",
    "Noto Sans Caucasian Albanian", "Noto Sans Chakma", "Noto Sans Cham", "Noto Sans Coptic",
    "Noto Sans Cuneiform", "Noto Sans Cypriot", "Noto Sans Duployan",
    "Noto Sans Egyptian Hieroglyphs", "Noto Sans Elbasan", "Noto Sans Glagolitic",
    "Noto Sans Gothic", "Noto Sans Gunjala Gondi", "Noto Sans Hanifi Rohingya",
    "Noto Sans Hanunoo", "Noto Sans Hatran", "Noto Sans Imperial Aramaic",
    "Noto Sans Inscriptional Pahlavi", "Noto Sans Inscriptional Parthian", "Noto Sans Javanese",
    "Noto Sans Kaithi", "Noto Sans Kayah Li", "Noto Sans Kharoshthi", "Noto Sans Khojki",
    "Noto Sans Khudawadi", "Noto Sans Lepcha", "Noto Sans Limbu", "Noto Sans Linear A",
    "Noto Sans Linear B", "Noto Sans Lisu", "Noto Sans Lycian", "Noto Sans Lydian",
    "Noto Sans Mahajani", "Noto Sans Mandaic", "Noto Sans Manichaean", "Noto Sans Marchen",
    "Noto Sans Masaram Gondi", "Noto Sans Meetei Mayek", "Noto Sans Mende Kikakui",
    "Noto Sans Meroitic", "Noto Sans Miao", "Noto Sans Modi", "Noto Sans Mongolian",
    "Noto Sans Mro", "Noto Sans Multani", "Noto Sans Nabataean", "Noto Sans New Tai Lue",
    "Noto Sans Newa", "Noto Sans Ol Chiki", "Noto Sans Old Hungarian", "Noto Sans Old Italic",
    "Noto Sans Old North Arabian", "Noto Sans Old Permic", "Noto Sans Old Persian",
    "Noto Sans Old South Arabian", "Noto Sans Old Turkic", "Noto Sans Osage",
    "Noto Sans Osmanya", "Noto Sans Pahawh Hmong", "Noto Sans Palmyrene",
    "Noto Sans Pau Cin Hau", "Noto Sans PhagsPa", "Noto Sans Phoenician",
    "Noto Sans Psalter Pahlavi", "Noto Sans Rejang", "Noto Sans Samaritan",
    "Noto Sans Saurashtra", "Noto Sans Sharada", "Noto Sans Siddham", "Noto Sans Sora Sompeng",
    "Noto Sans Sundanese", "Noto Sans Syloti Nagri", "Noto Sans Tagbanwa", "Noto Sans Tai Le",
    "Noto Sans Tai Tham", "Noto Sans Tai Viet", "Noto Sans Takri", "Noto Sans Thaana",
    "Noto Sans Tifinagh", "Noto Sans Tirhuta", "Noto Sans Ugaritic", "Noto Sans Vai",
    "Noto Sans Wancho", "Noto Sans Warang Citi", "Noto Sans Yi", "Noto Sans Zawgyi",
    "Noto Serif Ahom", "Noto Serif Balinese", "Noto Serif Hmong Nyiakeng", "Noto Serif Yezidi",
    "PortagoITC TT", "Princetown LET", "Raya", "STIXGeneral", "STIXIntegralsD",
    "STIXIntegralsSm", "STIXIntegralsUp", "STIXIntegralsUpD", "STIXIntegralsUpSm",
    "STIXNonUnicode", "STIXSizeFiveSym", "STIXSizeFourSym", "STIXSizeOneSym",
    "STIXSizeThreeSym", "STIXSizeTwoSym", "STIXVariants", "Santa Fe LET Plain", "Scheme",
    "SchoolHouse Cursive B", "SchoolHouse Printed A", "Seravek", "Somer", "Stone Sans ITC TT",
    "Stone Sans Sem ITC TT", "Stone Sans Sem ITC TT SemiIta", "Superclarendon", "Synchro LET",
    "The Hand Serif", "Times", "Tw Cen MT",
    "Type Embellishments One LET Embellishments One LET Plain", "Yaziji", "Zawra",
]

LINUX_SYSTEM = [
    "DejaVu Sans", "DejaVu Sans Mono", "DejaVu Serif", "Ubuntu", "Ubuntu Mono", "Ubuntu Sans",
    "Ubuntu Sans Mono",
]

SOURCES = {
    "windows-published": WINDOWS_PUBLISHED,
    "macos-published": MACOS_PUBLISHED,
    "linux-system": LINUX_SYSTEM,
}


def all_names(system: list[str]) -> list[dict]:
    """[{name, sources}] in list order: quoted generics first, then the lists above, then
    the recording system's own names (`system`)."""
    out: dict[str, list[str]] = {}
    for generic in CSS_GENERICS:
        out.setdefault(generic, []).append("css-generic-quoted")
    for source, names in [*SOURCES.items(), ("recording-system", system)]:
        for name in names:
            if source not in out.setdefault(name, []):
                out[name].append(source)
    return [{"name": name, "sources": sources} for name, sources in out.items()]


# --- the recording system's own font names -------------------------------------------


def _face_records(data: bytes, offset: int) -> dict:
    """Name IDs 1, 6 and 16 (Windows platform, en-US) and `head.fontRevision` of one face."""
    out: dict = {}
    tables = struct.unpack_from(">H", data, offset + 4)[0]
    for i in range(tables):
        tag, _sum, start, _length = struct.unpack_from(">4sIII", data, offset + 12 + 16 * i)
        if tag == b"head":
            out["revision"] = struct.unpack_from(">i", data, start + 4)[0]
        if tag != b"name":
            continue
        _fmt, count, strings = struct.unpack_from(">HHH", data, start)
        for j in range(count):
            pid, _eid, lid, nid, length, at = struct.unpack_from(">HHHHHH", data, start + 6 + 12 * j)
            if pid == 3 and lid == 0x409 and nid in (1, 6, 16):
                raw = data[start + strings + at:start + strings + at + length]
                out[nid] = raw.decode("utf-16-be", "replace")
    return out


def font_file_faces(data: bytes) -> list[dict]:
    """`_face_records` of each face of a font file (several for a collection)."""
    if data[:4] == b"ttcf":
        count = struct.unpack_from(">I", data, 8)[0]
        return [_face_records(data, struct.unpack_from(">I", data, 12 + 4 * k)[0])
                for k in range(count)]
    if data[:4] in (b"\x00\x01\x00\x00", b"OTTO", b"true"):
        return [_face_records(data, 0)]
    return []


def font_file_names(path: Path) -> list[dict]:
    return font_file_faces(path.read_bytes())


def windows_font_files() -> list[dict]:
    """Every file in the system font folder: name, registry name, faces."""
    import winreg

    folder = Path(os.environ["WINDIR"]) / "Fonts"
    registry = {}
    key = winreg.OpenKey(winreg.HKEY_LOCAL_MACHINE,
                         r"SOFTWARE\Microsoft\Windows NT\CurrentVersion\Fonts")
    index = 0
    while True:
        try:
            name, value, _kind = winreg.EnumValue(key, index)
        except OSError:
            break
        registry[os.path.basename(str(value)).lower()] = name
        index += 1
    out = []
    for path in sorted(p for p in folder.iterdir() if p.is_file()):
        try:
            faces = font_file_names(path)
        except (OSError, struct.error):
            faces = []
        out.append({"file": path.name, "registry": registry.get(path.name.lower()),
                    "faces": faces})
    return out


def _fon_family(registry_name: str) -> str:
    """'MS Sans Serif 8,10,12,14,18,24 (120)' -> 'MS Sans Serif'."""
    words = registry_name.split(" (")[0].split()
    while words and words[-1].replace(",", "").isdigit():
        words.pop()
    return " ".join(words)


def system_font_names() -> list[str]:
    """The recording system's own font family names, sorted (see the module docstring)."""
    names: set[str] = set()
    if platform.system() == "Windows":
        for entry in windows_font_files():
            for face in entry["faces"]:
                names.update(face[nid] for nid in (1, 16) if face.get(nid))
            if not entry["faces"] and entry["registry"]:
                names.add(_fon_family(entry["registry"]))
        return sorted(n for n in names if n)
    listing = subprocess.run(["fc-list", ":", "file", "family"], capture_output=True, text=True,
                             check=True).stdout
    for line in listing.splitlines():
        file, _, families = line.partition(": ")
        if file.startswith("/usr/share/fonts/"):
            names.update(f.strip() for f in families.split(",") if f.strip())
    return sorted(names)


def _system_font_paths() -> list[Path]:
    """Font files as the system lists them: on Windows the files of the system font folder
    (the registry's font entries name files there); on Linux every file fontconfig lists."""
    if platform.system() == "Windows":
        return sorted(p for p in (Path(os.environ["WINDIR"]) / "Fonts").iterdir() if p.is_file())
    listing = subprocess.run(["fc-list", ":", "file"], capture_output=True, text=True,
                             check=True).stdout
    return sorted({Path(line.rstrip(": \n")) for line in listing.splitlines() if line.strip()})


def font_identities(used: list[list]) -> list[list]:
    """[family, PostScript name, file SHA-256, `head.fontRevision`] for each distinct
    [family, PostScript name] Chrome reported, matched to a face of a system font file by
    PostScript name (name ID 6), else by family (name ID 1 or 16). The revision is the
    16.16 fixed-point value as a decimal string with three decimals; SHA-256 and revision
    are null when no face matches, and a name matched by several distinct files gets one
    entry per file."""
    import hashlib

    faces = []
    for path in _system_font_paths():
        try:
            data = path.read_bytes()
            records = font_file_faces(data)
        except (OSError, struct.error):
            continue
        digest = hashlib.sha256(data).hexdigest() if records else None
        faces += [(digest, record) for record in records]
    out = []
    for family, postscript in sorted({(u[0], u[1]) for u in used}):
        hits = [(d, r) for d, r in faces if postscript and r.get(6) == postscript] or \
               [(d, r) for d, r in faces if family in (r.get(1), r.get(16))]
        found = sorted({(d, f"{r['revision'] / 65536:.3f}" if "revision" in r else None)
                        for d, r in hits})
        for digest, revision in found or [(None, None)]:
            out.append([family, postscript, digest, revision])
    return out


if __name__ == "__main__":
    import json
    print(json.dumps(system_font_names(), indent=1, ensure_ascii=False))
