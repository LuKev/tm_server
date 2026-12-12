use crate::network::Layout;
pub use tm_core::features::*;

pub fn layout(channels: usize, blocks: usize) -> Layout {
    Layout {
        height: HEIGHT,
        width: WIDTH,
        spatial: PLANES,
        global: GLOBALS,
        action: ACTIONS,
        channels,
        blocks,
    }
}
