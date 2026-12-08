// Some EPUBs (Internet Archive scans, quick converters) break the spec in ways the
// Kobo eReader shrugs off but Kobo Desktop refuses to open. When a book needs it,
// we keep a fixed copy next to the data and serve that; the original is never touched.

use std::{
    collections::HashSet,
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
};

use zip::{write::SimpleFileOptions, CompressionMethod, ZipArchive, ZipWriter};

use super::models::Book;

fn slots(book: &Book) -> (PathBuf, PathBuf) {
    let stamp = book
        .modified
        .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|time| time.as_secs())
        .unwrap_or_default();
    let dir = crate::accounts::data_dir().join("repaired");
    (
        dir.join(format!("{}-{stamp}-{}.epub", book.id, book.size)),
        dir.join(format!("{}-{stamp}-{}.ok", book.id, book.size)),
    )
}

/// Size of the repaired copy, if one was already made.
pub fn repaired_size(book: &Book) -> Option<u64> {
    fs::metadata(slots(book).0).ok().map(|meta| meta.len())
}

/// Checks every book once and makes the copies ahead of the first download.
pub fn warm(books: Vec<Book>) {
    std::thread::spawn(move || {
        for book in &books {
            servable(book);
        }
    });
}

/// The file to send for this book: a repaired copy when the original needs one.
pub fn servable(book: &Book) -> PathBuf {
    if book.drm || !matches!(book.format(), "EPUB" | "KEPUB") {
        return book.path.clone();
    }

    let (fixed, clean) = slots(book);
    if fixed.exists() {
        return fixed;
    }
    if clean.exists() {
        return book.path.clone();
    }

    if let Some(dir) = fixed.parent() {
        let _ = fs::create_dir_all(dir);
    }
    match rebuild(&book.path, &fixed, &book.title) {
        Ok(true) => {
            tracing::info!("repaired epub for {}", book.title);
            fixed
        }
        Ok(false) => {
            let _ = fs::write(&clean, b"");
            book.path.clone()
        }
        Err(error) => {
            tracing::warn!("cannot repair {}: {error}", book.path.display());
            let _ = fs::remove_file(&fixed);
            book.path.clone()
        }
    }
}

fn rebuild(source: &Path, target: &Path, title: &str) -> std::io::Result<bool> {
    let mut zip = ZipArchive::new(fs::File::open(source)?).map_err(std::io::Error::other)?;

    let opf_path = {
        let mut container = String::new();
        zip.by_name("META-INF/container.xml")
            .map_err(std::io::Error::other)?
            .read_to_string(&mut container)?;
        let doc = roxmltree::Document::parse(&container).map_err(std::io::Error::other)?;
        doc.descendants()
            .find(|node| node.has_tag_name("rootfile"))
            .and_then(|node| node.attribute("full-path"))
            .map(str::to_string)
            .ok_or_else(|| std::io::Error::other("no rootfile"))?
    };

    let mut opf = String::new();
    zip.by_name(&opf_path)
        .map_err(std::io::Error::other)?
        .read_to_string(&mut opf)?;

    let Some(fixed) = fix_opf(&opf, title, "") else {
        return Ok(false);
    };

    let partial = target.with_extension("part");
    let mut out = ZipWriter::new(fs::File::create(&partial)?);
    let stored = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
    let deflated = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);

    out.start_file("mimetype", stored).map_err(std::io::Error::other)?;
    out.write_all(b"application/epub+zip")?;

    for index in 0..zip.len() {
        let entry = zip.by_index_raw(index).map_err(std::io::Error::other)?;
        let name = entry.name().map(|name| name.to_string()).unwrap_or_default();
        if name == "mimetype" {
            continue;
        }
        if name == opf_path {
            drop(entry);
            out.start_file(&name, deflated).map_err(std::io::Error::other)?;
            out.write_all(fixed.as_bytes())?;
            continue;
        }
        out.raw_copy_file(entry).map_err(std::io::Error::other)?;
    }

    out.finish().map_err(std::io::Error::other)?;
    fs::rename(&partial, target)?;
    Ok(true)
}

/// Returns the fixed package document, or None when it was already fine.
pub fn fix_opf(opf: &str, title: &str, language: &str) -> Option<String> {
    let doc = roxmltree::Document::parse(opf).ok()?;
    let ids: HashSet<&str> = doc
        .descendants()
        .filter(|node| node.has_tag_name("item"))
        .filter_map(|node| node.attribute("id"))
        .collect();
    let has = |name: &str| {
        doc.descendants()
            .any(|node| node.tag_name().name() == name && !node.text().unwrap_or("").trim().is_empty())
    };
    let missing_title = !has("title");
    let missing_language = !has("language");
    let dead_toc = doc
        .descendants()
        .find(|node| node.has_tag_name("spine"))
        .and_then(|node| node.attribute("toc"))
        .is_some_and(|toc| !ids.contains(toc));
    let dead_refs: Vec<String> = doc
        .descendants()
        .filter(|node| node.has_tag_name("itemref"))
        .filter_map(|node| node.attribute("idref"))
        .filter(|id| !ids.contains(id))
        .map(str::to_string)
        .collect();
    let html_items = opf.contains("media-type=\"text/html\"");

    if !(missing_title || missing_language || dead_toc || !dead_refs.is_empty() || html_items) {
        return None;
    }

    let mut out = opf.to_string();

    for id in &dead_refs {
        for quote in ['"', '\''] {
            let needle = format!("idref={quote}{id}{quote}");
            while let Some(at) = out.find(&needle) {
                let start = out[..at].rfind('<').unwrap_or(at);
                let end = out[at..].find('>').map(|end| at + end + 1).unwrap_or(out.len());
                let line_start = out[..start].rfind('\n').map(|n| n + 1).unwrap_or(start);
                let cut = if out[line_start..start].trim().is_empty() { line_start } else { start };
                let cut_end = if out[end..].starts_with('\n') && cut == line_start { end + 1 } else { end };
                out.replace_range(cut..cut_end, "");
            }
        }
    }

    if dead_toc {
        if let Some(at) = out.find("<spine") {
            let end = out[at..].find('>').map(|end| at + end).unwrap_or(out.len());
            let tag = &out[at..end];
            if let Some(toc) = tag.find(" toc=") {
                let quote = tag[toc + 5..].chars().next().unwrap_or('"');
                if let Some(close) = tag[toc + 6..].find(quote) {
                    out.replace_range(at + toc..at + toc + 6 + close + 1, "");
                }
            }
        }
    }

    if html_items {
        out = out.replace("media-type=\"text/html\"", "media-type=\"application/xhtml+xml\"");
    }

    let mut extra = String::new();
    if missing_title {
        extra.push_str(&format!("<dc:title>{}</dc:title>", escape(title)));
    }
    if missing_language {
        let language = if language.trim().is_empty() { "en" } else { language.trim() };
        extra.push_str(&format!("<dc:language>{}</dc:language>", escape(language)));
    }
    if !extra.is_empty() {
        let close = out.find("</metadata>").or_else(|| out.find("</opf:metadata>"))?;
        out.insert_str(close, &extra);
        if !out.contains("xmlns:dc=") {
            out = out.replacen("<metadata", "<metadata xmlns:dc=\"http://purl.org/dc/elements/1.1/\"", 1);
        }
    }

    roxmltree::Document::parse(&out).ok()?;
    Some(out)
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

#[cfg(test)]
mod tests {
    use super::fix_opf;

    #[test]
    fn repairs_archive_style_package() {
        let opf = r#"<?xml version='1.0' encoding='utf-8'?>
<package xmlns="http://www.idpf.org/2007/opf" version="3.0">
  <metadata xmlns:dc="http://purl.org/dc/elements/1.1/">
    <dc:identifier id="id">x</dc:identifier>
  </metadata>
  <manifest>
    <item href="notice.html" id="chapter_0" media-type="text/html"/>
    <item href="nav.xhtml" id="nav" media-type="application/xhtml+xml" properties="nav"/>
  </manifest>
  <spine toc="ncx">
    <itemref idref="cover"/>
    <itemref idref="nav"/>
    <itemref idref="chapter_0"/>
  </spine>
</package>"#;
        let fixed = fix_opf(opf, "Adventures & Co", "").unwrap();
        assert!(fixed.contains("<dc:title>Adventures &amp; Co</dc:title>"));
        assert!(fixed.contains("<dc:language>en</dc:language>"));
        assert!(!fixed.contains("idref=\"cover\""));
        assert!(!fixed.contains("toc="));
        assert!(!fixed.contains("text/html"));
        assert!(fixed.contains("idref=\"chapter_0\""));
    }

    #[test]
    fn leaves_good_package_alone() {
        let opf = r#"<package xmlns="http://www.idpf.org/2007/opf" version="3.0"><metadata xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:title>A</dc:title><dc:language>fr</dc:language></metadata><manifest><item href="a.xhtml" id="a" media-type="application/xhtml+xml"/></manifest><spine><itemref idref="a"/></spine></package>"#;
        assert!(fix_opf(opf, "A", "fr").is_none());
    }
}
