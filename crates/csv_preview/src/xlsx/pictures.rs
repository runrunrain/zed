use gpui::{Image, ImageFormat};
use roxmltree::{Document, Node};
use std::{
    collections::HashMap,
    fs::File,
    io::{BufReader, Read},
    sync::Arc,
};
type Archive = zip::ZipArchive<BufReader<File>>;

// DrawingML uses English Metric Units, with 914400 units per inch at 96 logical pixels.
const EMU: f32 = 9525.;

#[derive(Default, Clone, Copy)]
struct Marker {
    col: usize,
    row: usize,
    dx: f32,
    dy: f32,
}
impl Marker {
    fn read(node: Node) -> Option<Self> {
        let field = |key: &str| {
            node.children()
                .find(|n| n.has_tag_name(key))?
                .text()?
                .trim()
                .parse::<i64>()
                .ok()
        };
        let col = usize::try_from(field("col")?).ok()?;
        let row = usize::try_from(field("row")?).ok()?;
        if col >= 16384 || row >= 1048576 {
            return None;
        }
        Some(Self {
            col,
            row,
            dx: field("colOff").unwrap_or_default() as f32 / EMU,
            dy: field("rowOff").unwrap_or_default() as f32 / EMU,
        })
    }
    fn point(self, x: &[f32], y: &[f32]) -> Option<(f32, f32)> {
        Some((x.get(self.col)? + self.dx, y.get(self.row)? + self.dy))
    }
}

pub(super) struct Picture {
    start: Marker,
    end: Option<Marker>,
    extent: (f32, f32),
    pub image: Arc<Image>,
}
impl Picture {
    pub fn expand(&self, width: &mut usize, height: &mut usize) {
        for m in [Some(self.start), self.end].into_iter().flatten() {
            *width = (*width).max(m.col + 1);
            *height = (*height).max(m.row + 1);
        }
    }
    pub fn bounds(&self, x: &[f32], y: &[f32]) -> Option<(f32, f32, f32, f32)> {
        let (l, t) = self.start.point(x, y)?;
        let (r, b) = match self.end {
            Some(m) => m.point(x, y)?,
            None => (l + self.extent.0, t + self.extent.1),
        };
        (r > l && b > t && r - l <= 100000. && b - t <= 100000.).then_some((l, t, r, b))
    }
}

fn xml(zip: &mut Archive, path: &str) -> Option<String> {
    let mut s = String::new();
    zip.by_name(path).ok()?.read_to_string(&mut s).ok()?;
    Some(s)
}

fn resolve(parent: &str, target: &str) -> Option<String> {
    if target.contains(':') || target.contains('\\') {
        return None;
    }
    let mut parts = Vec::new();
    if !target.starts_with('/') {
        parts.extend(parent.split('/'));
        parts.pop();
    }
    for part in target.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            _ => parts.push(part),
        }
    }
    Some(parts.join("/"))
}

fn relations(zip: &mut Archive, path: &str, kind: &str) -> HashMap<String, String> {
    let mut result = HashMap::new();
    let Some((dir, file)) = path.rsplit_once('/') else {
        return result;
    };
    let Some(s) = xml(zip, &format!("{dir}/_rels/{file}.rels")) else {
        return result;
    };
    let Ok(doc) = Document::parse(&s) else {
        return result;
    };
    for n in doc.root_element().children().filter(Node::is_element) {
        if n.attribute("TargetMode") == Some("External")
            || !n.attribute("Type").is_some_and(|t| t.ends_with(kind))
        {
            continue;
        }
        if let (Some(id), Some(target)) = (
            n.attribute("Id"),
            n.attribute("Target").and_then(|v| resolve(path, v)),
        ) {
            result.insert(id.to_owned(), target);
        }
    }
    result
}

fn read_image(zip: &mut Archive, path: &str) -> Option<Arc<Image>> {
    let mut data = Vec::new();
    zip.by_name(path).ok()?.read_to_end(&mut data).ok()?;
    let format = match image::guess_format(&data).ok()? {
        image::ImageFormat::Png => ImageFormat::Png,
        image::ImageFormat::Jpeg => ImageFormat::Jpeg,
        image::ImageFormat::Gif => ImageFormat::Gif,
        image::ImageFormat::WebP => ImageFormat::Webp,
        image::ImageFormat::Bmp => ImageFormat::Bmp,
        image::ImageFormat::Tiff => ImageFormat::Tiff,
        image::ImageFormat::Ico => ImageFormat::Ico,
        _ => return None,
    };
    Some(Arc::new(Image::from_bytes(format, data)))
}

fn picture(anchor: Node, image: Arc<Image>) -> Option<Picture> {
    let child = |tag: &str| anchor.children().find(|n| n.has_tag_name(tag));
    let unit = |n: Node, key: &str| Some(n.attribute(key)?.parse::<i64>().ok()? as f32 / EMU);
    let start = if let Some(pos) = child("pos") {
        Marker {
            dx: unit(pos, "x")?,
            dy: unit(pos, "y")?,
            ..Marker::default()
        }
    } else {
        Marker::read(child("from")?)?
    };
    let end = child("to").and_then(Marker::read);
    let extent = if let Some(ext) = child("ext") {
        (unit(ext, "cx")?, unit(ext, "cy")?)
    } else {
        (0., 0.)
    };
    Some(Picture {
        start,
        end,
        extent,
        image,
    })
}

// Read OOXML relationships directly: some producers omit the xdr namespace prefix.
pub(super) fn read(zip: &mut Archive) -> HashMap<String, Vec<Picture>> {
    let mut sheets = HashMap::<String, Vec<Picture>>::new();
    let mut cache = HashMap::<String, Arc<Image>>::new();
    let book = "xl/workbook.xml";
    let Some(s) = xml(zip, book) else {
        return sheets;
    };
    let Ok(doc) = Document::parse(&s) else {
        return sheets;
    };
    let paths = relations(zip, book, "/worksheet");
    for sheet in doc.descendants().filter(|n| n.has_tag_name("sheet")) {
        let Some(name) = sheet.attribute("name") else {
            continue;
        };
        let Some(path) = sheet
            .attributes()
            .find(|a| a.name() == "id")
            .and_then(|a| paths.get(a.value()))
        else {
            continue;
        };
        for drawing in relations(zip, path, "/drawing").values() {
            let Some(raw) = xml(zip, drawing) else {
                continue;
            };
            let Ok(d) = Document::parse(&raw) else {
                continue;
            };
            let media = relations(zip, drawing, "/image");
            for anchor in d.root_element().children().filter(Node::is_element) {
                let Some(pic) = anchor.children().find(|n| n.has_tag_name("pic")) else {
                    continue;
                };
                let Some(key) = pic
                    .descendants()
                    .find(|n| n.has_tag_name("blip"))
                    .and_then(|n| n.attributes().find(|a| a.name() == "embed"))
                    .and_then(|a| media.get(a.value()))
                else {
                    continue;
                };
                let image = if let Some(i) = cache.get(key) {
                    i.clone()
                } else {
                    let Some(i) = read_image(zip, key) else {
                        continue;
                    };
                    cache.insert(key.clone(), i.clone());
                    i
                };
                if let Some(p) = picture(anchor, image) {
                    sheets.entry(name.to_owned()).or_default().push(p);
                }
            }
        }
    }
    sheets
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn anchors_respect_offsets_sizes_and_column_widths() {
        let x = [0., 64., 164.];
        let y = [0., 20., 55.];
        for (xml, expected) in [
            (
                "<oneCellAnchor><from><col>1</col><row>0</row><rowOff>9525</rowOff></from><ext cx='952500' cy='190500'/></oneCellAnchor>",
                (64., 1., 164., 21.),
            ),
            (
                "<twoCellAnchor><from><col>0</col><row>0</row><colOff>19050</colOff></from><to><col>1</col><row>1</row><rowOff>9525</rowOff></to></twoCellAnchor>",
                (2., 0., 64., 21.),
            ),
            (
                "<absoluteAnchor><pos x='9525' y='19050'/><ext cx='95250' cy='190500'/></absoluteAnchor>",
                (1., 2., 11., 22.),
            ),
        ] {
            let doc = Document::parse(xml).unwrap();
            let image = Arc::new(Image::from_bytes(ImageFormat::Png, Vec::new()));
            assert_eq!(
                picture(doc.root_element(), image).unwrap().bounds(&x, &y),
                Some(expected)
            );
        }
    }

    #[test]
    fn media_paths_stay_inside_workbook() {
        let base = "xl/drawings/drawing1.xml";
        for path in ["/xl/media/image1.png", "../media/image1.png"] {
            assert_eq!(resolve(base, path).as_deref(), Some("xl/media/image1.png"));
        }
        assert_eq!(resolve(base, "../../../image.png"), None);
        assert_eq!(resolve(base, "https://example.org/image.png"), None);
    }
}
