use super::{plain_text, BlockKind, ListItem};

pub(super) fn name(item: &ListItem) -> String {
    item.blocks
        .iter()
        .find_map(|block| match &block.kind {
            BlockKind::Paragraph(content) | BlockKind::Heading { content, .. } => {
                Some(plain_text(content))
            }
            _ => None,
        })
        .filter(|name| !name.trim().is_empty())
        .unwrap_or_else(|| "Task".into())
}
