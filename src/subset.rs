//! Keep all glyphs used by a page, including the layout dependencies needed to
//! shape the original text again in a reader with no installed fonts.
use crate::messages as msg;
use skera::{subset_font, Plan, SubsetFlags, DEFAULT_DROP_TABLES, DEFAULT_LAYOUT_FEATURES};
use skrifa::{
    raw::{collections::IntSet, TableProvider},
    FontRef, GlyphId, MetadataProvider, Tag,
};

#[derive(Default)]
pub(crate) struct Usage {
    glyphs: IntSet<GlyphId>,
    unicodes: IntSet<u32>,
}

pub(crate) struct Subset {
    pub bytes: Vec<u8>,
    pub extension: &'static str,
    pub weights: Option<(f32, f32)>,
}

impl Usage {
    pub fn include(&mut self, text: &str, ids: impl Iterator<Item = u32>) {
        self.unicodes.extend_unsorted(text.chars().map(u32::from));
        self.glyphs.extend_unsorted(ids.map(GlyphId::new));
    }

    pub fn subset(&self, bytes: &[u8], index: u32, family: &str) -> Result<Subset, String> {
        let (font, extension) =
            embeddable_face(bytes, index).ok_or_else(|| msg::embedding_denied(family))?;
        // Preserve script coverage and name records, including copyrights and
        // license notices. Skera computes substitution and composite closure.
        let plan = Plan::new(
            &self.glyphs,
            &self.unicodes,
            &font,
            SubsetFlags::default(),
            &DEFAULT_DROP_TABLES.iter().copied().collect(),
            &IntSet::all(),
            &DEFAULT_LAYOUT_FEATURES.iter().copied().collect(),
            &IntSet::all(),
            &IntSet::all(),
        );
        let bytes = subset_font(&font, &plan).map_err(|e| msg::subset_failed(family, e))?;
        let weights = font
            .axes()
            .get_by_tag(Tag::new(b"wght"))
            .map(|axis| (axis.min_value(), axis.max_value()));
        Ok(Subset {
            bytes,
            extension,
            weights,
        })
    }
}

// Accept installable standalone faces only. In particular, fsType 0x0100
// forbids subsetting even when the font otherwise permits embedding.
fn embeddable_face(bytes: &[u8], index: u32) -> Option<(FontRef<'_>, &'static str)> {
    let format = match bytes.get(..4)? {
        b"OTTO" => "otf",
        b"\0\x01\0\0" => "ttf",
        _ => return None,
    };
    let font = FontRef::from_index(bytes, index).ok()?;
    (font.os2().ok()?.fs_type() == 0).then_some((font, format))
}

#[cfg(test)]
mod tests {
    use super::embeddable_face;

    #[test]
    fn embedding_requires_a_standalone_installable_face() {
        // A single OS/2 v0 table. Keep the test independent of installed fonts.
        let embedding_format =
            |bytes: &[u8], index| embeddable_face(bytes, index).map(|(_, ext)| ext);
        let mut bytes = [0u8; 28 + 78];
        bytes[..4].copy_from_slice(b"\0\x01\0\0");
        bytes[5] = 1;
        bytes[12..16].copy_from_slice(b"OS/2");
        bytes[20..24].copy_from_slice(&28u32.to_be_bytes());
        bytes[24..28].copy_from_slice(&78u32.to_be_bytes());
        assert_eq!(embedding_format(&bytes, 0), Some("ttf"));
        for flags in [2u16, 4, 8, 0x100, 0x102, 0x200] {
            bytes[36..38].copy_from_slice(&flags.to_be_bytes());
            assert_eq!(embedding_format(&bytes, 0), None);
        }
        bytes[..4].copy_from_slice(b"OTTO");
        bytes[36..38].copy_from_slice(&0u16.to_be_bytes());
        assert_eq!(embedding_format(&bytes, 0), Some("otf"));
        bytes[..4].copy_from_slice(b"ttcf");
        assert_eq!(embedding_format(&bytes, 0), None);
    }
}
