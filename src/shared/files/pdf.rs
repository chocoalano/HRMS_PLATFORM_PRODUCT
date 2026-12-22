//! A PDF of plain monospaced text, which is all an export or a letter needs. The font is one every
//! reader has, so nothing is embedded; it holds Latin-1, and what is outside it reads as `?`.

/// The two ways up of an A4 sheet.
#[derive(Clone, Copy)]
pub enum Paper {
    Portrait,
    Landscape,
}

const SIZE: f32 = 8.0;
const LEADING: f32 = 10.0;
const MARGIN: f32 = 36.0;
/// A Courier character is six tenths of its size wide.
const ADVANCE: f32 = SIZE * 0.6;
/// The space between two columns of a table.
const GAP: usize = 2;
const NARROWEST: usize = 4;

impl Paper {
    fn size(self) -> (f32, f32) {
        match self {
            Self::Portrait => (595.0, 842.0),
            Self::Landscape => (842.0, 595.0),
        }
    }

    /// How many characters fit on one line.
    pub fn width(self) -> usize {
        ((self.size().0 - 2.0 * MARGIN) / ADVANCE) as usize
    }

    fn height(self) -> usize {
        ((self.size().1 - 2.0 * MARGIN) / LEADING) as usize
    }
}

/// The lines over as many pages as they need, each page under the same heading. Lines longer than
/// the page are cut into more lines, never dropped.
pub fn document(paper: Paper, heading: &[String], body: &[String]) -> Vec<u8> {
    let fit = |lines: &[String]| -> Vec<String> { lines.iter().flat_map(|line| wrap(line, paper.width())).collect() };
    let (heading, body) = (fit(heading), fit(body));
    let room = paper.height().saturating_sub(heading.len()).max(1);
    let mut pages: Vec<&[String]> = body.chunks(room).collect();
    if pages.is_empty() {
        pages.push(&[]);
    }

    let (width, height) = paper.size();
    // Objects 1 to 3 are the catalog, the list of pages and the font; each page then takes two.
    let kids: Vec<String> = (0..pages.len()).map(|page| format!("{} 0 R", 4 + page * 2)).collect();
    let mut objects = vec![
        b"<< /Type /Catalog /Pages 2 0 R >>".to_vec(),
        format!("<< /Type /Pages /Kids [{}] /Count {} >>", kids.join(" "), pages.len()).into_bytes(),
        b"<< /Type /Font /Subtype /Type1 /BaseFont /Courier /Encoding /WinAnsiEncoding >>".to_vec(),
    ];
    for (page, lines) in pages.iter().enumerate() {
        objects.push(
            format!(
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {width} {height}] \
                 /Resources << /Font << /F1 3 0 R >> >> /Contents {} 0 R >>",
                5 + page * 2
            )
            .into_bytes(),
        );
        let mut text = format!("BT /F1 {SIZE} Tf {LEADING} TL {MARGIN} {} Td\n", height - MARGIN - SIZE).into_bytes();
        for line in heading.iter().chain(*lines) {
            text.push(b'(');
            escape(line, &mut text);
            text.extend_from_slice(b") Tj T*\n");
        }
        text.extend_from_slice(b"ET");
        objects.push(stream(&text));
    }

    assemble(&objects)
}

/// One line of a framed sheet, in the middle of the page.
pub struct Centred {
    pub text: String,
    pub size: f32,
    pub bold: bool,
    /// The room left above it, in points.
    pub space: f32,
}

/// One page with a double frame and every line in the middle of it: what a certificate needs. A
/// line wider than the frame goes on to the next.
pub fn framed(paper: Paper, lines: &[Centred]) -> Vec<u8> {
    const OUTER: f32 = 24.0;
    const INNER: f32 = 32.0;
    let (width, height) = paper.size();
    let room = width - 4.0 * INNER;
    let laid: Vec<(&Centred, String, f32)> = lines
        .iter()
        .flat_map(|line| {
            let most = (room / (line.size * 0.6)) as usize;
            wrap(&line.text, most)
                .into_iter()
                .enumerate()
                .map(move |(part, text)| (line, text, if part == 0 { line.space } else { 0.0 }))
        })
        .collect();
    let tall: f32 = laid.iter().map(|(line, _, space)| line.size * 1.3 + space).sum();

    let mut content = format!(
        "2 w {OUTER} {OUTER} {} {} re S 0.5 w {INNER} {INNER} {} {} re S\n",
        width - 2.0 * OUTER,
        height - 2.0 * OUTER,
        width - 2.0 * INNER,
        height - 2.0 * INNER
    )
    .into_bytes();
    // From the top of the block, which stands in the middle of the page.
    let mut baseline = f32::midpoint(height, tall);
    for (line, text, space) in laid {
        baseline -= line.size * 1.3 + space;
        let wide = text.chars().count() as f32 * line.size * 0.6;
        let font = if line.bold { "F2" } else { "F1" };
        content.extend_from_slice(
            format!(
                "BT /{font} {} Tf {:.1} {:.1} Td (",
                line.size,
                (width - wide) / 2.0,
                baseline
            )
            .as_bytes(),
        );
        escape(&text, &mut content);
        content.extend_from_slice(b") Tj ET\n");
    }

    let objects = vec![
        b"<< /Type /Catalog /Pages 2 0 R >>".to_vec(),
        b"<< /Type /Pages /Kids [5 0 R] /Count 1 >>".to_vec(),
        b"<< /Type /Font /Subtype /Type1 /BaseFont /Courier /Encoding /WinAnsiEncoding >>".to_vec(),
        b"<< /Type /Font /Subtype /Type1 /BaseFont /Courier-Bold /Encoding /WinAnsiEncoding >>".to_vec(),
        format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {width} {height}] \
             /Resources << /Font << /F1 3 0 R /F2 4 0 R >> >> /Contents 6 0 R >>"
        )
        .into_bytes(),
        stream(&content),
    ];

    assemble(&objects)
}

/// The text of a string object, as the standard fonts read it.
fn escape(line: &str, into: &mut Vec<u8>) {
    for character in line.chars() {
        let byte = latin(character);
        if matches!(byte, b'(' | b')' | b'\\') {
            into.push(b'\\');
        }
        into.push(byte);
    }
}

fn stream(content: &[u8]) -> Vec<u8> {
    let mut stream = format!("<< /Length {} >>\nstream\n", content.len()).into_bytes();
    stream.extend_from_slice(content);
    stream.extend_from_slice(b"\nendstream");

    stream
}

/// The objects as a file, numbered from 1 in the order given, with the table of where each is.
fn assemble(objects: &[Vec<u8>]) -> Vec<u8> {
    let mut bytes = b"%PDF-1.4\n".to_vec();
    let mut offsets = Vec::with_capacity(objects.len());
    for (index, object) in objects.iter().enumerate() {
        offsets.push(bytes.len());
        bytes.extend_from_slice(format!("{} 0 obj\n", index + 1).as_bytes());
        bytes.extend_from_slice(object);
        bytes.extend_from_slice(b"\nendobj\n");
    }
    let table = bytes.len();
    let count = objects.len() + 1;
    bytes.extend_from_slice(format!("xref\n0 {count}\n0000000000 65535 f \n").as_bytes());
    for offset in offsets {
        bytes.extend_from_slice(format!("{offset:010} 00000 n \n").as_bytes());
    }
    bytes
        .extend_from_slice(format!("trailer\n<< /Size {count} /Root 1 0 R >>\nstartxref\n{table}\n%%EOF\n").as_bytes());

    bytes
}

fn latin(character: char) -> u8 {
    match character {
        ' '..='~' | '\u{A0}'..='\u{FF}' => character as u8,
        '‘' | '’' => b'\'',
        '“' | '”' => b'"',
        '–' | '—' => b'-',
        '\t' => b' ',
        _ => b'?',
    }
}

/// The text as lines of at most `width` characters, broken between words where it can be. A line
/// break in the text stays one.
pub fn wrap(text: &str, width: usize) -> Vec<String> {
    let width = width.max(1);
    let mut lines = Vec::new();
    for paragraph in text.split('\n') {
        let mut line = String::new();
        let mut length = 0;
        // The spaces between words are kept, so that the columns of a table stay in line.
        for word in paragraph.split_inclusive(' ') {
            let size = word.trim_end().chars().count();
            if length > 0 && length + size > width {
                lines.push(std::mem::take(&mut line).trim_end().to_owned());
                length = 0;
            }
            for character in word.chars() {
                if length == width {
                    if character == ' ' {
                        continue;
                    }
                    lines.push(std::mem::take(&mut line).trim_end().to_owned());
                    length = 0;
                }
                line.push(character);
                length += 1;
            }
        }
        lines.push(line.trim_end().to_owned());
    }

    lines
}

/// The rows as lines no wider than `width`: the first row and a rule under it, apart so that each
/// page can repeat them, and then the others. A value wider than its column goes on to the next
/// line of the same column.
pub fn table(rows: &[Vec<String>], width: usize) -> (Vec<String>, Vec<String>) {
    let columns = rows.iter().map(Vec::len).max().unwrap_or_default();
    let mut widths: Vec<usize> = (0..columns)
        .map(|column| {
            rows.iter()
                .filter_map(|row| row.get(column))
                .map(|value| value.chars().count())
                .max()
                .unwrap_or_default()
                .max(1)
        })
        .collect();
    let gaps = GAP * columns.saturating_sub(1);
    while widths.iter().sum::<usize>() + gaps > width {
        let Some(widest) = widths
            .iter_mut()
            .max_by_key(|width| **width)
            .filter(|width| **width > NARROWEST)
        else {
            break;
        };
        *widest -= 1;
    }

    let mut lines = Vec::new();
    let mut head = Vec::new();
    for (at, row) in rows.iter().enumerate() {
        let cells: Vec<Vec<String>> = widths
            .iter()
            .enumerate()
            .map(|(column, width)| {
                let value = row.get(column).map(|value| value.replace(['\n', '\r'], " "));
                wrap(value.as_deref().unwrap_or_default(), *width)
            })
            .collect();
        for part in 0..cells.iter().map(Vec::len).max().unwrap_or_default() {
            let line: Vec<String> = cells
                .iter()
                .zip(&widths)
                .map(|(cell, width)| format!("{:<width$}", cell.get(part).map(String::as_str).unwrap_or_default()))
                .collect();
            lines.push(line.join(&" ".repeat(GAP)).trim_end().to_owned());
        }
        if at == 0 {
            let total = widths.iter().sum::<usize>() + gaps;
            lines.push("-".repeat(total.min(width)));
            head = std::mem::take(&mut lines);
        }
    }

    (head, lines)
}
