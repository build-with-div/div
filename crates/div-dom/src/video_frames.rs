//! The frames that `video` elements show, by node.

use crate::{CanvasFrame, Document, NodeId};

impl Document {
    /// Set the frame that a node with
    /// [`ReplacedResourceKind::VideoFrame`](crate::ReplacedResourceKind::VideoFrame)
    /// shows. It is opaque here, as a canvas's is.
    pub fn set_video_frame(&mut self, node: NodeId, frame: CanvasFrame) {
        self.video_frames.insert(node, frame);
    }

    /// The frame of video the node shows, if it has one.
    #[inline]
    pub fn video_frame(&self, node: NodeId) -> Option<&CanvasFrame> {
        self.video_frames.get(&node)
    }

    /// How many nodes have a frame of video.
    pub fn video_frame_count(&self) -> usize {
        self.video_frames.len()
    }

    /// Let go of the node's frame of video. Returns whether it had one.
    pub fn clear_video_frame(&mut self, node: NodeId) -> bool {
        self.video_frames.remove(&node).is_some()
    }
}

#[cfg(test)]
mod tests {
    use crate::{CanvasFrame, Document, ElementTag};
    use std::sync::Arc;

    #[test]
    fn each_node_has_its_own_frame() {
        let mut document = Document::new();
        let [first, second] = [(); 2].map(|()| document.create_node(ElementTag::Video));
        let frame: CanvasFrame = Arc::new(1_u8);
        document.set_video_frame(first, frame.clone());
        assert!(Arc::ptr_eq(document.video_frame(first).unwrap(), &frame));
        assert!(document.video_frame(second).is_none());
        assert_eq!(document.video_frame_count(), 1);
        assert!(document.clear_video_frame(first));
        assert!(!document.clear_video_frame(first));
        assert!(document.video_frame(first).is_none());
        // Nothing else holds it.
        assert_eq!(Arc::strong_count(&frame), 1);
    }
}
