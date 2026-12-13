//! 定跡I/O。Native Book v4、外部reader、変換用の所有IRを提供する。
//!
//! Native形式の候補手参照は[`NativeBook`]、編集は[`NativeBookEditor`]を使う。

use crate::board::{PackedSfen, PackedSfenError, Ply, Position};
use crate::types::{Color, Square};

mod control;
mod database;
mod error;
mod native;
mod patch;
mod sbk;
mod writer;
mod ybb;
mod yaneuraou;

pub use control::BookControl;
pub use database::{
    BookCandidate, BookDatabase, BookDatabaseEntry, BookEntryMetadata, BookMoveMetadata,
    BookPosition, SbkEntryMetadata, SbkEvalMetadata, SbkMoveMetadata, YaneuraOuEntryMetadata,
    YaneuraOuMoveMetadata,
};
pub use error::BookError;
pub use native::*;
pub use patch::{BookDatabaseEdit, BookDatabasePatch, BookPatchWritePhase, BookPatchWriteProgress};
pub use sbk::{
    SbkBook, SbkDiagnostics, SbkEntries, SbkEntry, SbkEval, SbkMove, SbkOpenProgress,
    SbkWriteOptions,
};
pub use writer::{YaneuraOuDb2016WriteOptions, YaneuraOuDb2016Writer};
pub use yaneuraou::{
    YaneuraOuAccessMode, YaneuraOuBook, YaneuraOuBookDiagnostics, YaneuraOuBookEntries,
    YaneuraOuBookEntry, YaneuraOuBookMove, YaneuraOuBookOpenOptions, YaneuraOuValidationProgress,
};
pub use ybb::{
    YbbBook, YbbBookOpenOptions, YbbDiagnostics, YbbEntries, YbbEntry, YbbMatchingEntries, YbbMove,
    YbbStorageMode, YbbValidationMode, YbbValidationProgress, YbbWriteOptions, YbbWriter,
};

// 定跡の圧縮キーは双玉に限定する。詰将棋用の片玉と無玉は受け付けない。
impl PackedSfen {
    fn require_book_kings(&self) -> Result<&Self, PackedSfenError> {
        for (color, field) in [Color::BLACK, Color::WHITE].into_iter().zip(self.king_fields()) {
            if usize::from(field) >= Square::COUNT {
                return Err(PackedSfenError::InvalidKingSquare { color, square: field.into() });
            }
        }
        Ok(self)
    }
}

impl Position {
    fn try_to_book_key(&self) -> Result<PackedSfen, PackedSfenError> {
        for color in [Color::BLACK, Color::WHITE] {
            let square = self.king_square(color);
            if !square.is_valid() {
                return Err(PackedSfenError::InvalidKingSquare {
                    color,
                    square: square.raw() as u16,
                });
            }
        }
        self.try_to_packed_sfen()
    }

    fn set_book_key(&mut self, key: &PackedSfen, ply: Ply) -> Result<(), PackedSfenError> {
        self.set_packed_sfen(key.require_book_kings()?, false, ply)
    }
}
