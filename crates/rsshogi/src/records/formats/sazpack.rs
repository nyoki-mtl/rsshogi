//! 自己対局教師データ用の sazpack (`SAZ2`)。

pub use super::sazpack_selfplay::*;

pub type SazError = SazSelfplayError;
pub type SazGame = SazSelfplayGame;
pub type SazPosition = SazSelfplayPosition;
pub type SazPolicyEntry = SazSelfplayPolicyEntry;
pub type SazChunkError = SazSelfplayChunkError;
pub type SazMoveQ = SazSelfplayMoveQ;
pub type SazChunk = SazSelfplayChunk;
pub type IndexedSazChunk = IndexedSazSelfplayChunk;

pub use deserialize_selfplay_chunk as deserialize_chunk;
pub use deserialize_selfplay_chunk_indexed as deserialize_chunk_indexed;
pub use deserialize_selfplay_chunk_indexed_with_move_q as deserialize_chunk_indexed_with_move_q;
pub use deserialize_selfplay_chunk_with_move_q as deserialize_chunk_with_move_q;
pub use serialize_selfplay_chunk as serialize_chunk;
pub use serialize_selfplay_chunk_with_move_q as serialize_chunk_with_move_q;
