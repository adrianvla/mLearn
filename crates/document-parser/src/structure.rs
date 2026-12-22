use super::*;
use crate::inline::{inline, push_text};
use archive::{Archive, resolve};
use xml::{Node, Piece};

/// Authored ID -> (block identity, byte offset within that block).
pub(super) type Anchors = BTreeMap<String, (String, usize)>;

pub(super) fn collect_blocks(
    node: &Node,
    source: &str,
    resource: &str,
    limits: Limits,
    document: &mut Document,
    archive: &Archive<'_>,
    style_cache: &mut writing::StyleCache,
) -> Result<(Option<WritingMode>, Anchors), Error> {
    let mut anchors = BTreeMap::new();
    let styles = writing::Styles::read(node, resource, archive, style_cache)?;
    let root = node
        .elements()
        .next()
        .ok_or_else(|| invalid("missing XHTML root"))?;
    let mode = styles.mode(root, None)?;
    Flow {
        source,
        resource,
        limits,
        document,
        archive,
        styles: &styles,
        mode: None,
        preserve: false,
        anchors: &mut anchors,
        pending: Vec::new(),
    }
    .walk(node)?;
    Ok((mode, anchors))
}

struct Flow<'a, 'b> {
    /// The chapter's XHTML, read once by the spine walk; inline SVG is cut from it.
    source: &'a str,
    resource: &'a str,
    limits: Limits,
    document: &'a mut Document,
    archive: &'a Archive<'b>,
    styles: &'a writing::Styles,
    mode: Option<WritingMode>,
    /// Inside `pre`, source whitespace is content.
    preserve: bool,
    anchors: &'a mut Anchors,
    pending: Vec<String>,
}
fn structural(name: &str) -> bool {
    matches!(
        name,
        "html"
            | "body"
            | "section"
            | "article"
            | "div"
            | "p"
            | "h1"
            | "h2"
            | "h3"
            | "h4"
            | "h5"
            | "h6"
            | "li"
            | "ol"
            | "ul"
            | "blockquote"
            | "figure"
            | "figcaption"
            | "pre"
            | "dl"
            | "dt"
            | "dd"
    )
}
/// Authored IDs become block identity and are copied into every anchor, so they are
/// bounded before use; 448 bytes leaves room for a `::text-byte:N` suffix within
/// storage's 512-byte identifier bound.
fn node_id(node: &Node) -> Result<String, Error> {
    match node.attrs.get("id") {
        Some(id) => {
            check(id.len(), 448, "authored ID bytes")?;
            Ok(id.clone())
        }
        None => Ok(format!("xml-byte:{}", node.start)),
    }
}
impl Flow<'_, '_> {
    fn push(&mut self, mut value: Block) -> Result<(), Error> {
        check(
            self.document.blocks.len().saturating_add(1),
            self.limits.blocks,
            "blocks",
        )?;
        check(
            value.text.len(),
            self.limits.block_bytes,
            "canonical block bytes",
        )?;
        value.writing_mode = self.mode;
        for id in self.pending.drain(..) {
            self.anchors.insert(id, (value.id.clone(), 0));
        }
        self.document.blocks.push(value);
        Ok(())
    }
    fn walk(&mut self, node: &Node) -> Result<(), Error> {
        if !matches!(node.name.as_str(), "head" | "script" | "style")
            && let Some(id) = node.attrs.get("id")
        {
            self.pending.push(id.clone());
        }
        let inherited = (self.mode, self.preserve);
        self.mode = self.styles.mode(node, inherited.0)?;
        self.preserve |= node.name == "pre";
        let result = self.walk_contents(node);
        (self.mode, self.preserve) = inherited;
        result
    }
    fn walk_contents(&mut self, node: &Node) -> Result<(), Error> {
        match node.name.as_str() {
            "head" | "script" | "style" => return Ok(()),
            "table" | "math" | "audio" | "video" | "iframe" | "object" | "switch" => {
                return Err(Error::Unsupported("complex XHTML content"));
            }
            "img" | "svg" => return self.image(node),
            "rtc" => return Err(Error::Unsupported("complex ruby grouping")),
            "ruby" => {
                let mut text = String::new();
                let mut readings = Vec::new();
                let mut anchors = Vec::new();
                inline(
                    node,
                    &mut text,
                    &mut readings,
                    &mut anchors,
                    self.limits,
                    self.preserve,
                )?;
                self.flush(node, &mut text, &mut readings, &mut anchors, 0)?;
                return Ok(());
            }
            _ => {}
        }
        let mut text = String::new();
        let mut readings = Vec::new();
        let mut anchors = Vec::new();
        let mut offset = 0usize;
        for piece in &node.children {
            match piece {
                Piece::Text(value) => push_text(&mut text, value, self.preserve),
                Piece::Element(child)
                    if structural(&child.name) || matches!(child.name.as_str(), "img" | "svg") =>
                {
                    offset = self.flush(node, &mut text, &mut readings, &mut anchors, offset)?;
                    self.walk(child)?;
                }
                Piece::Element(child) => {
                    // A span/link may wrap an image or block; recurse without flattening it.
                    if child
                        .descendants("*")
                        .any(|n| structural(&n.name) || matches!(n.name.as_str(), "img" | "svg"))
                        || self.styles.mode(child, self.mode)? != self.mode
                    {
                        offset =
                            self.flush(node, &mut text, &mut readings, &mut anchors, offset)?;
                        self.walk(child)?;
                    } else {
                        inline(
                            child,
                            &mut text,
                            &mut readings,
                            &mut anchors,
                            self.limits,
                            self.preserve,
                        )?;
                    }
                }
            }
            check(text.len(), self.limits.block_bytes, "canonical block bytes")?;
        }
        self.flush(node, &mut text, &mut readings, &mut anchors, offset)?;
        Ok(())
    }
    fn flush(
        &mut self,
        node: &Node,
        text: &mut String,
        readings: &mut Vec<Reading>,
        anchors: &mut Vec<(String, usize)>,
        offset: usize,
    ) -> Result<usize, Error> {
        let length = text.len();
        // Inter-element indentation has no authored reading content.
        if text.trim().is_empty() && !self.preserve {
            text.clear();
            readings.clear();
            self.pending.extend(anchors.drain(..).map(|(id, _)| id));
            return Ok(offset.saturating_add(length));
        }
        if !self.preserve {
            // The run before a block's end is collapsed but not yet trimmed.
            text.truncate(text.trim_end_matches(' ').len());
            for reading in readings.iter_mut() {
                reading.end = ByteOffset(reading.end.0.min(text.len()));
            }
            for (_, at) in anchors.iter_mut() {
                *at = (*at).min(text.len());
            }
        }
        let id = if offset == 0 {
            node_id(node)?
        } else {
            format!("{}::text-byte:{offset}", node_id(node)?)
        };
        self.push(block(
            self.resource,
            id.clone(),
            &node.name,
            std::mem::take(text),
            Some(Span {
                start: ByteOffset(node.start),
                end: ByteOffset(node.end),
            }),
            std::mem::take(readings),
        ))?;
        for (anchor, offset) in anchors.drain(..) {
            self.anchors.insert(anchor, (id.clone(), offset));
        }
        Ok(offset.saturating_add(length))
    }
    fn image(&mut self, node: &Node) -> Result<(), Error> {
        let known = |document: &Document, resource: &str| {
            document
                .images
                .iter()
                .any(|image| image.resource == resource)
        };
        let resource = match node.name.as_str() {
            "img" => {
                let src = node.attr("src")?;
                // An image outside or absent from the package (e.g. an unbundled gaiji
                // glyph) is skipped; the surrounding text still opens.
                let Some(resource) = resolve(self.resource, src)
                    .ok()
                    .filter(|resource| self.archive.contains(resource))
                else {
                    self.document
                        .warn(format!("skipped missing EPUB image: {src}"));
                    return Ok(());
                };
                // Manifest images were inflated once into the document; references reuse them.
                if !known(self.document, &resource) {
                    return Err(invalid("image absent from manifest"));
                }
                resource
            }
            "svg" => {
                let bytes = self
                    .source
                    .as_bytes()
                    .get(node.start..node.end)
                    .ok_or_else(|| invalid("SVG source container"))?;
                let resource = format!("{}#xml-byte:{}", self.resource, node.start);
                if !known(self.document, &resource) {
                    self.document.images.push(ImageResource {
                        resource: resource.clone(),
                        media_type: "image/svg+xml".into(),
                        bytes: bytes.to_vec(),
                    });
                }
                resource
            }
            _ => return Err(invalid("expected image")),
        };
        let mut image = block(
            self.resource,
            node_id(node)?,
            "image",
            node.attrs
                .get("alt")
                .or_else(|| node.attrs.get("aria-label"))
                .cloned()
                .or_else(|| {
                    node.elements()
                        .find(|node| node.name == "title")
                        .map(Node::text)
                })
                .unwrap_or_default(),
            Some(Span {
                start: ByteOffset(node.start),
                end: ByteOffset(node.end),
            }),
            Vec::new(),
        );
        image.image = Some(resource);
        self.push(image)
    }
}
