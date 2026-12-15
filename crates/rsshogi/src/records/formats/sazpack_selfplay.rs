//! 自己対局教師データ用の sazpack codec。
//!
//! 旧 sazpack schema を置換するための `SAZ2` contract を実装する。

use crate::{
    board::PackedSfen,
    records::formats::sbinpack::{
        decode_uleb128_u32_bounded, encode_uleb128_u32, game_result_from_u8,
    },
    types::{EnteringKingRule, GameResult, Move},
};
use std::ops::Range;

pub const SAZPACK_SELFPLAY_MAGIC: [u8; 4] = *b"SAZ2";
pub const SAZPACK_SELFPLAY_VERSION: u8 = 4;
/// 着手 Q セクションを持つ SAZ2 のバージョン。
pub const SAZPACK_SELFPLAY_MOVE_Q_VERSION: u8 = 5;
const HEADER_LEN: usize = 10;
const MOVE_Q_RECORD_LEN: usize = 18;
const U32_LEN: usize = size_of::<u32>();
const MAX_PREALLOC: usize = 1024;
/// played(2) + root_wdl(6) + outcome_wdl(6) + raw_wdl(6) + raw_mate(2)
/// + raw_moves_left(2) + plies_left(2) + requested_visits(4)
/// + target_weight_milli(2) + exploration_flags(1) + mate tag(1)
const POSITION_FIXED_LEN: usize = 34;
/// mv(2) + prior(2) + raw_prior(2) + visits(>=1)
/// + lower(1) + upper(1)
const POLICY_ENTRY_MIN_LEN: usize = 9;

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum SazSelfplayError {
    #[error("invalid sazpack selfplay magic")]
    InvalidMagic,
    #[error("unsupported sazpack selfplay version: {0}")]
    UnsupportedVersion(u8),
    #[error("unsupported sazpack selfplay flags: {0}")]
    UnsupportedFlags(u8),
    #[error("truncated sazpack selfplay data")]
    Truncated,
    #[error("trailing bytes after sazpack selfplay chunk")]
    TrailingBytes,
    #[error("invalid game result: {0}")]
    InvalidGameResult(u8),
    #[error("invalid termination reason: {0}")]
    InvalidTerminationReason(u8),
    #[error("invalid entering king rule: {0}")]
    InvalidEnteringKingRule(u8),
    #[error("invalid outcome bound: {0}")]
    InvalidOutcomeBound(u8),
    #[error("invalid optional mate tag: {0}")]
    InvalidMateTag(u8),
    #[error("count exceeds u32")]
    CountOverflow,
    #[error("quantized distribution must sum to 65535")]
    InvalidDistributionSum,
}

/// 着手 Q 対応のチャンク入出力エラー。
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
#[non_exhaustive]
pub enum SazSelfplayChunkError {
    #[error(transparent)]
    Core(#[from] SazSelfplayError),
    #[error("invalid move-q section length")]
    InvalidMoveQSectionLength,
    #[error("move-q position count mismatch")]
    MoveQPositionCountMismatch,
    #[error("non-zero move-q bitmap padding")]
    NonZeroMoveQPadding,
    #[error("move-q best_index out of range")]
    MoveQBestIndexOutOfRange,
    #[error("non-finite move-q value")]
    NonFiniteMoveQValue,
}

#[repr(u8)]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SazTerminationReason {
    NoLegalMoves = 0,
    RepetitionDraw = 1,
    PerpetualCheckWin = 2,
    PerpetualCheckLoss = 3,
    RepetitionSuperior = 4,
    RepetitionInferior = 5,
    EnteringKingDeclaration = 6,
    MaxGamePlies = 7,
    /// 敗者側が投了して終局した。終局局面には合法手が残る。
    ///
    /// 自己対局で評価値の閾値により手番側（最後に記録された局面の手番）の負けを確定させる
    /// 打ち切りもこれに含める。
    /// 勝者は `game_result` が持つ。
    Resignation = 8,
    /// 投了を伴わずに、外部の裁定で結果を確定させて終局した。終局局面には合法手が残る。
    ///
    /// 手番側の勝ちを宣言する打ち切りと、引き分けを宣言する打ち切りの双方を指す。
    /// 引き分け裁定では `game_result` が [`GameResult::DrawByAdjudication`] になる。
    Adjudication = 9,
}

impl TryFrom<u8> for SazTerminationReason {
    type Error = SazSelfplayError;

    fn try_from(value: u8) -> Result<Self, Self::Error> {
        match value {
            0 => Ok(Self::NoLegalMoves),
            1 => Ok(Self::RepetitionDraw),
            2 => Ok(Self::PerpetualCheckWin),
            3 => Ok(Self::PerpetualCheckLoss),
            4 => Ok(Self::RepetitionSuperior),
            5 => Ok(Self::RepetitionInferior),
            6 => Ok(Self::EnteringKingDeclaration),
            7 => Ok(Self::MaxGamePlies),
            8 => Ok(Self::Resignation),
            9 => Ok(Self::Adjudication),
            _ => Err(SazSelfplayError::InvalidTerminationReason(value)),
        }
    }
}

#[repr(u8)]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SazOutcomeBound {
    Loss = 0,
    Draw = 1,
    Win = 2,
}

impl TryFrom<u8> for SazOutcomeBound {
    type Error = SazSelfplayError;

    fn try_from(value: u8) -> Result<Self, Self::Error> {
        match value {
            0 => Ok(Self::Loss),
            1 => Ok(Self::Draw),
            2 => Ok(Self::Win),
            _ => Err(SazSelfplayError::InvalidOutcomeBound(value)),
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SazWdl {
    pub win: u16,
    pub draw: u16,
    pub loss: u16,
}

impl SazWdl {
    pub const TOTAL: u32 = u16::MAX as u32;

    fn validate(self) -> Result<(), SazSelfplayError> {
        if u32::from(self.win) + u32::from(self.draw) + u32::from(self.loss) == Self::TOTAL {
            Ok(())
        } else {
            Err(SazSelfplayError::InvalidDistributionSum)
        }
    }
}

/// policy prior の残余。量子化分布の合計が `SazWdl::TOTAL` に一致することを検証する。
///
/// 合計を積み上げて比較する形にはしない。entry 数は payload 長でしか縛られず、
/// 信頼できない入力では u32 累積が 65537 件で `u32::MAX`（= 65535 × 65537）に達し、
/// それ以降はラップして偽の合計 65535 が成立するため。残余からの減算にすれば
/// `checked_sub` が超過をその場で捉え、桁溢れが原理的に起きない。
struct PriorBudget(u32);

impl PriorBudget {
    const fn new() -> Self {
        Self(SazWdl::TOTAL)
    }

    /// prior を 1 件分だけ残余から引く。残余を超えた時点で失敗する。
    fn take(&mut self, prior: u16) -> Result<(), SazSelfplayError> {
        self.0 =
            self.0.checked_sub(u32::from(prior)).ok_or(SazSelfplayError::InvalidDistributionSum)?;
        Ok(())
    }

    /// 残余がちょうど 0、すなわち合計が `SazWdl::TOTAL` に一致することを確認する。
    fn finish(self) -> Result<(), SazSelfplayError> {
        if self.0 == 0 { Ok(()) } else { Err(SazSelfplayError::InvalidDistributionSum) }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SazSelfplayPolicyEntry {
    pub mv: Move,
    /// 探索が実際に使った prior。root では Dirichlet noise 適用後の値になる。
    pub prior: u16,
    /// noise も proven-edge 抑制もかける前の、ネットワークが出したままの prior。
    ///
    /// `prior` と同じ量子化で、合法手全体の合計が [`SazWdl::TOTAL`] にちょうど一致する。
    /// 探索定数の校正と target 変換の評価を分離するために保存する。
    pub raw_prior: u16,
    /// 探索終了時に root がこの手へ保持していた累積訪問数。
    ///
    /// 木の再利用で引き継いだ訪問を含むため、今回の探索で増えた分だけを表す値ではない。
    pub visits: u32,
    pub lower: SazOutcomeBound,
    pub upper: SazOutcomeBound,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SazSelfplayPosition {
    pub played: Move,
    /// 探索後の root 集約 WDL。
    pub root_wdl: SazWdl,
    /// root 局面に対してネットワークが出したままの WDL。探索集約を通していない。
    pub raw_wdl: SazWdl,
    /// mate head の確率を `u16 / 65535` で量子化した値。
    pub raw_mate: u16,
    /// moves-left head の予測手数。`plies * 32` の固定小数で、分解能は 1/32 手。
    ///
    /// 対局結果から導く [`Self::plies_left`] とは別の量である。混同しないこと。
    pub raw_moves_left: u16,
    pub outcome_wdl: SazWdl,
    pub plies_left: u16,
    pub requested_visits: u32,
    pub target_weight_milli: u16,
    pub exploration_flags: u8,
    pub mate: Option<i16>,
    pub policy: Vec<SazSelfplayPolicyEntry>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SazSelfplayGame {
    pub stem_packed_sfen: PackedSfen,
    pub game_result: GameResult,
    pub termination_reason: SazTerminationReason,
    pub entering_king_rule: EnteringKingRule,
    pub positions: Vec<SazSelfplayPosition>,
}

/// A decoded game together with its exact payload byte range in the source chunk.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct IndexedSazSelfplayGame {
    pub game: SazSelfplayGame,
    pub payload_range: Range<usize>,
}

/// 1 局面の着手 Q レコード。
///
/// 浮動小数点フィールドはすべて有限値（`NaN` と `±inf` を除く）を格納する。
/// 値域（`Q ∈ [-1, 1]`、`best_draw ∈ [0, 1]`、`best_moves_left >= 1` など）や
/// 投了・裁定の最終行を欠測とする規則は codec ではなく生産側・利用側の契約とする。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SazSelfplayMoveQ {
    /// 温度なしの選択規則で選ぶ最善手に対応する、局面の `policy` 内の 0 始まり添字。
    pub best_index: u16,
    /// 最善手の着手直前の探索 Q（根の手番から見た勝率−敗率）。
    pub best_q: f32,
    /// 実際に指した手の着手直前の探索 Q（根の手番から見た勝率−敗率）。
    pub played_q: f32,
    /// 温度なしで選ぶ最善手の引き分け確率（旧サイドカーの `best_d` に対応）。
    pub best_draw: f32,
    /// 最善手を含めた残り手数の探索推定（手数単位の `f32`、旧サイドカーの `best_m` に対応）。
    ///
    /// [`SazSelfplayPosition::raw_moves_left`]（`手数 * 32` の固定小数）とは単位・表現が異なる。
    pub best_moves_left: f32,
}

impl SazSelfplayMoveQ {
    fn values(self) -> [f32; 4] {
        [self.best_q, self.played_q, self.best_draw, self.best_moves_left]
    }

    fn validate(self, policy_len: usize) -> Result<(), SazSelfplayChunkError> {
        if usize::from(self.best_index) >= policy_len {
            return Err(SazSelfplayChunkError::MoveQBestIndexOutOfRange);
        }
        if !self.values().into_iter().all(f32::is_finite) {
            return Err(SazSelfplayChunkError::NonFiniteMoveQValue);
        }
        Ok(())
    }
}

/// SAZ2 の対局と着手 Q。
#[derive(Clone, Debug, PartialEq)]
pub struct SazSelfplayChunk {
    pub games: Vec<SazSelfplayGame>,
    /// v4 は全体が `None`。v5 は対局順・局面順に並び、欠測局面は `None`。
    pub move_q: Option<Vec<Vec<Option<SazSelfplayMoveQ>>>>,
}

/// 入力バイト列内での対局および着手 Q の範囲を保持した SAZ2 チャンク。
#[derive(Clone, Debug, PartialEq)]
pub struct IndexedSazSelfplayChunk {
    pub games: Vec<IndexedSazSelfplayGame>,
    /// v4 は全体が `None`。v5 は対局順・局面順に並び、欠測局面は `None`。
    pub move_q: Option<Vec<Vec<Option<SazSelfplayMoveQ>>>>,
    /// 長さフィールドから始まる着手 Q セクション全体の範囲。v4 では `None`。
    pub move_q_range: Option<Range<usize>>,
}

pub fn serialize_selfplay_chunk(games: &[SazSelfplayGame]) -> Result<Vec<u8>, SazSelfplayError> {
    let mut payload = Vec::new();
    for game in games {
        serialize_game(game, &mut payload)?;
    }
    let payload_len = u32::try_from(payload.len()).map_err(|_| SazSelfplayError::CountOverflow)?;
    let mut out = Vec::with_capacity(HEADER_LEN + payload.len());
    out.extend_from_slice(&SAZPACK_SELFPLAY_MAGIC);
    out.push(SAZPACK_SELFPLAY_VERSION);
    out.push(0);
    out.extend_from_slice(&payload_len.to_le_bytes());
    out.extend_from_slice(&payload);
    Ok(out)
}

/// 対局と局面ごとの着手 Q を SAZ2 v5 にシリアライズする。
///
/// 全局面が欠測の場合や局面が 0 件の場合も v5 を出力する。
///
/// # Errors
///
/// 対局と着手 Q の形状が一致しないか、対局データ・着手 Q が不正な場合にエラーを返す。
pub fn serialize_selfplay_chunk_with_move_q(
    games: &[SazSelfplayGame],
    move_q: &[Vec<Option<SazSelfplayMoveQ>>],
) -> Result<Vec<u8>, SazSelfplayChunkError> {
    if move_q.len() != games.len()
        || games.iter().zip(move_q).any(|(game, row)| game.positions.len() != row.len())
    {
        return Err(SazSelfplayChunkError::MoveQPositionCountMismatch);
    }
    let mut position_count = 0usize;
    let mut record_count = 0usize;
    for (game, row) in games.iter().zip(move_q) {
        position_count =
            position_count.checked_add(row.len()).ok_or(SazSelfplayError::CountOverflow)?;
        for (position, record) in game.positions.iter().zip(row) {
            if let Some(record) = record {
                record.validate(position.policy.len())?;
                record_count += 1;
            }
        }
    }
    let wire_position_count =
        u32::try_from(position_count).map_err(|_| SazSelfplayError::CountOverflow)?;
    let bitmap_len = position_count.div_ceil(8);
    let section_len = move_q_section_len(bitmap_len, record_count)
        .and_then(|len| u32::try_from(len).ok())
        .ok_or(SazSelfplayError::CountOverflow)?;

    let mut out = serialize_selfplay_chunk(games)?;
    let extra_len = usize::try_from(section_len)
        .ok()
        .and_then(|len| len.checked_add(U32_LEN))
        .ok_or(SazSelfplayError::CountOverflow)?;
    out.reserve(extra_len);
    out[4] = SAZPACK_SELFPLAY_MOVE_Q_VERSION;
    out.extend_from_slice(&section_len.to_le_bytes());
    out.extend_from_slice(&wire_position_count.to_le_bytes());
    let bitmap_start = out.len();
    out.resize(bitmap_start + bitmap_len, 0);
    for (index, record) in move_q.iter().flatten().enumerate() {
        if let Some(record) = record {
            out[bitmap_start + index / 8] |= 1 << (index % 8);
            out.extend_from_slice(&record.best_index.to_le_bytes());
            for value in record.values() {
                out.extend_from_slice(&value.to_le_bytes());
            }
        }
    }
    Ok(out)
}

fn move_q_section_len(bitmap_len: usize, record_count: usize) -> Option<usize> {
    U32_LEN.checked_add(bitmap_len)?.checked_add(MOVE_Q_RECORD_LEN.checked_mul(record_count)?)
}

fn serialize_game(game: &SazSelfplayGame, out: &mut Vec<u8>) -> Result<(), SazSelfplayError> {
    out.extend_from_slice(&game.stem_packed_sfen.data);
    out.push(game.game_result as u8);
    out.push(game.termination_reason as u8);
    out.push(entering_king_rule_to_u8(game.entering_king_rule));
    encode_uleb128_u32(
        u32::try_from(game.positions.len()).map_err(|_| SazSelfplayError::CountOverflow)?,
        out,
    );
    for position in &game.positions {
        serialize_position(position, out)?;
    }
    Ok(())
}

fn serialize_position(
    position: &SazSelfplayPosition,
    out: &mut Vec<u8>,
) -> Result<(), SazSelfplayError> {
    position.root_wdl.validate()?;
    position.outcome_wdl.validate()?;
    position.raw_wdl.validate()?;
    let mut prior_budget = PriorBudget::new();
    let mut raw_prior_budget = PriorBudget::new();
    for entry in &position.policy {
        prior_budget.take(entry.prior)?;
        raw_prior_budget.take(entry.raw_prior)?;
    }
    prior_budget.finish()?;
    raw_prior_budget.finish()?;
    out.extend_from_slice(&position.played.raw().to_le_bytes());
    for wdl in [position.root_wdl, position.outcome_wdl, position.raw_wdl] {
        out.extend_from_slice(&wdl.win.to_le_bytes());
        out.extend_from_slice(&wdl.draw.to_le_bytes());
        out.extend_from_slice(&wdl.loss.to_le_bytes());
    }
    out.extend_from_slice(&position.raw_mate.to_le_bytes());
    out.extend_from_slice(&position.raw_moves_left.to_le_bytes());
    out.extend_from_slice(&position.plies_left.to_le_bytes());
    out.extend_from_slice(&position.requested_visits.to_le_bytes());
    out.extend_from_slice(&position.target_weight_milli.to_le_bytes());
    out.push(position.exploration_flags);
    match position.mate {
        Some(value) => {
            out.push(1);
            out.extend_from_slice(&value.to_le_bytes());
        }
        None => out.push(0),
    }
    encode_uleb128_u32(
        u32::try_from(position.policy.len()).map_err(|_| SazSelfplayError::CountOverflow)?,
        out,
    );
    for entry in &position.policy {
        out.extend_from_slice(&entry.mv.raw().to_le_bytes());
        out.extend_from_slice(&entry.prior.to_le_bytes());
        out.extend_from_slice(&entry.raw_prior.to_le_bytes());
        encode_uleb128_u32(entry.visits, out);
        out.push(entry.lower as u8);
        out.push(entry.upper as u8);
    }
    Ok(())
}

pub fn deserialize_selfplay_chunk(input: &[u8]) -> Result<Vec<SazSelfplayGame>, SazSelfplayError> {
    deserialize_selfplay_chunk_indexed(input)
        .map(|games| games.into_iter().map(|entry| entry.game).collect())
}

/// Decode a chunk while retaining each game's exact source payload range.
pub fn deserialize_selfplay_chunk_indexed(
    input: &[u8],
) -> Result<Vec<IndexedSazSelfplayGame>, SazSelfplayError> {
    if input.len() < HEADER_LEN {
        return Err(SazSelfplayError::Truncated);
    }
    if input[..4] != SAZPACK_SELFPLAY_MAGIC {
        return Err(SazSelfplayError::InvalidMagic);
    }
    if input[4] != SAZPACK_SELFPLAY_VERSION {
        return Err(SazSelfplayError::UnsupportedVersion(input[4]));
    }
    if input[5] != 0 {
        return Err(SazSelfplayError::UnsupportedFlags(input[5]));
    }
    let payload_len = u32::from_le_bytes(input[6..10].try_into().unwrap()) as usize;
    let end = HEADER_LEN.checked_add(payload_len).ok_or(SazSelfplayError::Truncated)?;
    if end > input.len() {
        return Err(SazSelfplayError::Truncated);
    }
    if end != input.len() {
        return Err(SazSelfplayError::TrailingBytes);
    }
    let mut cursor = HEADER_LEN;
    let mut games = Vec::new();
    while cursor < end {
        let start = cursor;
        let game = deserialize_game(input, &mut cursor, end)?;
        games.push(IndexedSazSelfplayGame { game, payload_range: start..cursor });
    }
    Ok(games)
}

/// SAZ2 v4 または v5 を読み、対局と着手 Q を返す。
///
/// # Errors
///
/// ヘッダ、対局データ、または着手 Q セクションが不正な場合にエラーを返す。
pub fn deserialize_selfplay_chunk_with_move_q(
    input: &[u8],
) -> Result<SazSelfplayChunk, SazSelfplayChunkError> {
    let IndexedSazSelfplayChunk { games, move_q, .. } =
        deserialize_selfplay_chunk_indexed_with_move_q(input)?;
    Ok(SazSelfplayChunk { games: games.into_iter().map(|entry| entry.game).collect(), move_q })
}

/// SAZ2 v4 または v5 を読み、対局と着手 Q の入力内でのバイト範囲も返す。
///
/// # Errors
///
/// ヘッダ、対局データ、または着手 Q セクションが不正な場合にエラーを返す。
pub fn deserialize_selfplay_chunk_indexed_with_move_q(
    input: &[u8],
) -> Result<IndexedSazSelfplayChunk, SazSelfplayChunkError> {
    if input.len() < HEADER_LEN {
        return Err(SazSelfplayError::Truncated.into());
    }
    if input[..4] != SAZPACK_SELFPLAY_MAGIC {
        return Err(SazSelfplayError::InvalidMagic.into());
    }
    let version = input[4];
    if !matches!(version, SAZPACK_SELFPLAY_VERSION | SAZPACK_SELFPLAY_MOVE_Q_VERSION) {
        return Err(SazSelfplayError::UnsupportedVersion(version).into());
    }
    if input[5] != 0 {
        return Err(SazSelfplayError::UnsupportedFlags(input[5]).into());
    }
    let mut cursor = 6;
    let payload_len =
        usize::try_from(read_u32(input, &mut cursor)).map_err(|_| SazSelfplayError::Truncated)?;
    let end = HEADER_LEN.checked_add(payload_len).ok_or(SazSelfplayError::Truncated)?;
    if end > input.len() {
        return Err(SazSelfplayError::Truncated.into());
    }
    if version == SAZPACK_SELFPLAY_VERSION && end != input.len() {
        return Err(SazSelfplayError::TrailingBytes.into());
    }
    let mut games = Vec::new();
    let mut position_count = 0usize;
    while cursor < end {
        let start = cursor;
        let game = deserialize_game(input, &mut cursor, end)?;
        position_count = position_count
            .checked_add(game.positions.len())
            .ok_or(SazSelfplayError::CountOverflow)?;
        games.push(IndexedSazSelfplayGame { game, payload_range: start..cursor });
    }
    if version == SAZPACK_SELFPLAY_VERSION {
        return Ok(IndexedSazSelfplayChunk { games, move_q: None, move_q_range: None });
    }
    let move_q = deserialize_move_q_section(&input[end..], &games, position_count)?;
    Ok(IndexedSazSelfplayChunk {
        games,
        move_q: Some(move_q),
        move_q_range: Some(end..input.len()),
    })
}

fn deserialize_move_q_section(
    input: &[u8],
    games: &[IndexedSazSelfplayGame],
    position_count: usize,
) -> Result<Vec<Vec<Option<SazSelfplayMoveQ>>>, SazSelfplayChunkError> {
    use SazSelfplayChunkError::{
        InvalidMoveQSectionLength, MoveQPositionCountMismatch, NonZeroMoveQPadding,
    };

    let mut cursor = 0;
    if input.len() < U32_LEN {
        return Err(SazSelfplayError::Truncated.into());
    }
    let section_len =
        usize::try_from(read_u32(input, &mut cursor)).map_err(|_| SazSelfplayError::Truncated)?;
    match section_len.cmp(&(input.len() - U32_LEN)) {
        std::cmp::Ordering::Greater => return Err(SazSelfplayError::Truncated.into()),
        std::cmp::Ordering::Less => return Err(SazSelfplayError::TrailingBytes.into()),
        std::cmp::Ordering::Equal => {}
    }
    if section_len < U32_LEN {
        return Err(InvalidMoveQSectionLength);
    }
    if usize::try_from(read_u32(input, &mut cursor)).ok() != Some(position_count) {
        return Err(MoveQPositionCountMismatch);
    }
    let bitmap_len = position_count.div_ceil(8);
    let bitmap_end = cursor.checked_add(bitmap_len).ok_or(InvalidMoveQSectionLength)?;
    let bitmap = input.get(cursor..bitmap_end).ok_or(InvalidMoveQSectionLength)?;
    let used_bits = position_count % 8;
    if used_bits != 0 && bitmap[bitmap_len - 1] >> used_bits != 0 {
        return Err(NonZeroMoveQPadding);
    }
    let record_count = bitmap.iter().map(|byte| byte.count_ones() as usize).sum();
    if move_q_section_len(bitmap_len, record_count) != Some(section_len) {
        return Err(InvalidMoveQSectionLength);
    }

    cursor = bitmap_end;
    let mut position_index = 0;
    let mut move_q = Vec::with_capacity(games.len());
    for entry in games {
        let mut row = Vec::with_capacity(entry.game.positions.len());
        for position in &entry.game.positions {
            let present = bitmap[position_index / 8] & (1 << (position_index % 8)) != 0;
            position_index += 1;
            if present {
                let record = SazSelfplayMoveQ {
                    best_index: read_u16(input, &mut cursor),
                    best_q: f32::from_bits(read_u32(input, &mut cursor)),
                    played_q: f32::from_bits(read_u32(input, &mut cursor)),
                    best_draw: f32::from_bits(read_u32(input, &mut cursor)),
                    best_moves_left: f32::from_bits(read_u32(input, &mut cursor)),
                };
                record.validate(position.policy.len())?;
                row.push(Some(record));
            } else {
                row.push(None);
            }
        }
        move_q.push(row);
    }
    Ok(move_q)
}

fn deserialize_game(
    input: &[u8],
    cursor: &mut usize,
    end: usize,
) -> Result<SazSelfplayGame, SazSelfplayError> {
    if *cursor + 35 > end {
        return Err(SazSelfplayError::Truncated);
    }
    let mut stem = PackedSfen::default();
    stem.data.copy_from_slice(&input[*cursor..*cursor + 32]);
    *cursor += 32;
    let game_result = game_result_from_u8(input[*cursor])
        .ok_or(SazSelfplayError::InvalidGameResult(input[*cursor]))?;
    *cursor += 1;
    let termination_reason = SazTerminationReason::try_from(input[*cursor])?;
    *cursor += 1;
    let entering_king_rule = entering_king_rule_from_u8(input[*cursor])?;
    *cursor += 1;
    let count = read_uleb(input, cursor, end)?;
    let mut positions = Vec::with_capacity((count as usize).min(MAX_PREALLOC));
    for _ in 0..count {
        positions.push(deserialize_position(input, cursor, end)?);
    }
    Ok(SazSelfplayGame {
        stem_packed_sfen: stem,
        game_result,
        termination_reason,
        entering_king_rule,
        positions,
    })
}

fn deserialize_position(
    input: &[u8],
    cursor: &mut usize,
    end: usize,
) -> Result<SazSelfplayPosition, SazSelfplayError> {
    if *cursor + POSITION_FIXED_LEN > end {
        return Err(SazSelfplayError::Truncated);
    }
    let played = Move::from_raw(read_u16(input, cursor));
    let root_wdl = read_wdl(input, cursor)?;
    let outcome_wdl = read_wdl(input, cursor)?;
    let raw_wdl = read_wdl(input, cursor)?;
    let raw_mate = read_u16(input, cursor);
    let raw_moves_left = read_u16(input, cursor);
    let plies_left = read_u16(input, cursor);
    let requested_visits = read_u32(input, cursor);
    let target_weight_milli = read_u16(input, cursor);
    let exploration_flags = input[*cursor];
    *cursor += 1;
    let mate = match input[*cursor] {
        0 => {
            *cursor += 1;
            None
        }
        1 => {
            *cursor += 1;
            if *cursor + 2 > end {
                return Err(SazSelfplayError::Truncated);
            }
            Some(read_i16(input, cursor))
        }
        tag => return Err(SazSelfplayError::InvalidMateTag(tag)),
    };
    let count = read_uleb(input, cursor, end)?;
    let mut policy = Vec::with_capacity((count as usize).min(MAX_PREALLOC));
    let mut prior_budget = PriorBudget::new();
    let mut raw_prior_budget = PriorBudget::new();
    for _ in 0..count {
        if *cursor + POLICY_ENTRY_MIN_LEN > end {
            return Err(SazSelfplayError::Truncated);
        }
        let mv = Move::from_raw(read_u16(input, cursor));
        let prior = read_u16(input, cursor);
        prior_budget.take(prior)?;
        let raw_prior = read_u16(input, cursor);
        raw_prior_budget.take(raw_prior)?;
        let visits = read_uleb(input, cursor, end)?;
        if *cursor + 2 > end {
            return Err(SazSelfplayError::Truncated);
        }
        let lower = SazOutcomeBound::try_from(input[*cursor])?;
        *cursor += 1;
        let upper = SazOutcomeBound::try_from(input[*cursor])?;
        *cursor += 1;
        policy.push(SazSelfplayPolicyEntry { mv, prior, raw_prior, visits, lower, upper });
    }
    prior_budget.finish()?;
    raw_prior_budget.finish()?;
    Ok(SazSelfplayPosition {
        played,
        root_wdl,
        outcome_wdl,
        raw_wdl,
        raw_mate,
        raw_moves_left,
        plies_left,
        requested_visits,
        target_weight_milli,
        exploration_flags,
        mate,
        policy,
    })
}

fn read_wdl(input: &[u8], cursor: &mut usize) -> Result<SazWdl, SazSelfplayError> {
    let wdl = SazWdl {
        win: read_u16(input, cursor),
        draw: read_u16(input, cursor),
        loss: read_u16(input, cursor),
    };
    wdl.validate()?;
    Ok(wdl)
}

fn read_u16(input: &[u8], cursor: &mut usize) -> u16 {
    let value = u16::from_le_bytes([input[*cursor], input[*cursor + 1]]);
    *cursor += 2;
    value
}

fn read_i16(input: &[u8], cursor: &mut usize) -> i16 {
    let value = i16::from_le_bytes([input[*cursor], input[*cursor + 1]]);
    *cursor += 2;
    value
}

fn read_u32(input: &[u8], cursor: &mut usize) -> u32 {
    let value = u32::from_le_bytes(input[*cursor..*cursor + 4].try_into().unwrap());
    *cursor += 4;
    value
}

fn read_uleb(input: &[u8], cursor: &mut usize, end: usize) -> Result<u32, SazSelfplayError> {
    decode_uleb128_u32_bounded(input, cursor, end).ok_or(SazSelfplayError::Truncated)
}

const fn entering_king_rule_to_u8(rule: EnteringKingRule) -> u8 {
    match rule {
        EnteringKingRule::None => 0,
        EnteringKingRule::Point24 => 1,
        EnteringKingRule::Point24Handicap => 2,
        EnteringKingRule::Point27 => 3,
        EnteringKingRule::Point27Handicap => 4,
        EnteringKingRule::TryRule => 5,
        EnteringKingRule::Unset => 6,
    }
}

fn entering_king_rule_from_u8(value: u8) -> Result<EnteringKingRule, SazSelfplayError> {
    match value {
        0 => Ok(EnteringKingRule::None),
        1 => Ok(EnteringKingRule::Point24),
        2 => Ok(EnteringKingRule::Point24Handicap),
        3 => Ok(EnteringKingRule::Point27),
        4 => Ok(EnteringKingRule::Point27Handicap),
        5 => Ok(EnteringKingRule::TryRule),
        6 => Ok(EnteringKingRule::Unset),
        _ => Err(SazSelfplayError::InvalidEnteringKingRule(value)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::board::hirate_position;

    fn fixture() -> SazSelfplayGame {
        SazSelfplayGame {
            stem_packed_sfen: hirate_position().to_packed_sfen(),
            game_result: GameResult::DrawByMaxPlies,
            termination_reason: SazTerminationReason::MaxGamePlies,
            entering_king_rule: EnteringKingRule::Point27,
            positions: vec![SazSelfplayPosition {
                played: Move::from_usi("7g7f").unwrap(),
                root_wdl: SazWdl { win: 20_000, draw: 25_535, loss: 20_000 },
                outcome_wdl: SazWdl { win: 0, draw: u16::MAX, loss: 0 },
                raw_wdl: SazWdl { win: 20_000, draw: 25_535, loss: 20_000 },
                raw_mate: 0,
                raw_moves_left: 32,
                plies_left: 1,
                requested_visits: 800,
                target_weight_milli: 1000,
                exploration_flags: 3,
                mate: None,
                policy: vec![
                    SazSelfplayPolicyEntry {
                        mv: Move::from_usi("7g7f").unwrap(),
                        prior: 50_000,
                        raw_prior: 50_000,
                        visits: 500,
                        lower: SazOutcomeBound::Loss,
                        upper: SazOutcomeBound::Win,
                    },
                    SazSelfplayPolicyEntry {
                        mv: Move::from_usi("2g2f").unwrap(),
                        prior: 15_535,
                        raw_prior: 15_535,
                        visits: 300,
                        lower: SazOutcomeBound::Draw,
                        upper: SazOutcomeBound::Win,
                    },
                ],
            }],
        }
    }

    #[test]
    fn selfplay_roundtrip_preserves_typed_fields() {
        let game = fixture();
        let bytes = serialize_selfplay_chunk(std::slice::from_ref(&game)).unwrap();
        assert_eq!(&bytes[..4], b"SAZ2");
        assert_eq!(deserialize_selfplay_chunk(&bytes).unwrap(), vec![game]);
    }

    fn move_q_fixture() -> SazSelfplayMoveQ {
        SazSelfplayMoveQ {
            best_index: 1,
            best_q: 0.75,
            played_q: -0.5,
            best_draw: 0.125,
            best_moves_left: 32.5,
        }
    }

    fn assert_chunk_error(input: &[u8], error: SazSelfplayChunkError) {
        assert_eq!(deserialize_selfplay_chunk_with_move_q(input).unwrap_err(), error);
        assert_eq!(deserialize_selfplay_chunk_indexed_with_move_q(input).unwrap_err(), error);
    }

    #[test]
    fn move_q_decode_accepts_v4_without_move_q() {
        let games = vec![fixture()];
        let bytes = serialize_selfplay_chunk(&games).unwrap();
        let indexed = deserialize_selfplay_chunk_indexed(&bytes).unwrap();
        assert_eq!(
            deserialize_selfplay_chunk_with_move_q(&bytes).unwrap(),
            SazSelfplayChunk { games, move_q: None }
        );
        assert_eq!(
            deserialize_selfplay_chunk_indexed_with_move_q(&bytes).unwrap(),
            IndexedSazSelfplayChunk { games: indexed, move_q: None, move_q_range: None }
        );
        let mut trailing = bytes;
        trailing.push(0);
        assert_chunk_error(&trailing, SazSelfplayError::TrailingBytes.into());
    }

    #[test]
    fn move_q_roundtrip_preserves_v4_payload_ranges_and_v5_wire_order() {
        let mut first = fixture();
        first.positions.resize(7, first.positions[0].clone());
        let mut second = fixture();
        second.positions.resize(2, second.positions[0].clone());
        let games = vec![first, second];
        let record = move_q_fixture();
        let last = SazSelfplayMoveQ {
            best_index: 0,
            best_q: -1.0,
            played_q: 0.5,
            best_draw: 0.25,
            best_moves_left: 129.0,
        };
        let mut first_row = vec![None; 7];
        first_row[6] = Some(record);
        let move_q = vec![first_row, vec![None, Some(last)]];
        let v4 = serialize_selfplay_chunk(&games).unwrap();
        let v5 = serialize_selfplay_chunk_with_move_q(&games, &move_q).unwrap();
        assert_eq!(v5[4], 5);
        assert_eq!(&v5[..4], &v4[..4]);
        let section_start = v4.len();
        assert_eq!(&v5[5..section_start], &v4[5..]);
        // 9 局面のうち 6 番目と 8 番目にレコードがある。各レコードは 18 バイト。
        assert_eq!(
            &v5[section_start..],
            &[
                42, 0, 0, 0, 9, 0, 0, 0, 0x40, 0x01, 1, 0, 0, 0, 0x40, 0x3f, 0, 0, 0, 0xbf, 0, 0,
                0, 0x3e, 0, 0, 0x02, 0x42, 0, 0, 0, 0, 0x80, 0xbf, 0, 0, 0, 0x3f, 0, 0, 0x80, 0x3e,
                0, 0, 0x01, 0x43,
            ]
        );
        assert_eq!(deserialize_selfplay_chunk(&v5), Err(SazSelfplayError::UnsupportedVersion(5)));
        assert_eq!(
            deserialize_selfplay_chunk_indexed(&v5),
            Err(SazSelfplayError::UnsupportedVersion(5))
        );
        let indexed = deserialize_selfplay_chunk_indexed_with_move_q(&v5).unwrap();
        assert_eq!(indexed.games, deserialize_selfplay_chunk_indexed(&v4).unwrap());
        let first_end = serialize_selfplay_chunk(&games[..1]).unwrap().len();
        assert_eq!(indexed.games[0].payload_range, HEADER_LEN..first_end);
        assert_eq!(indexed.games[1].payload_range, first_end..section_start);
        assert_eq!(indexed.move_q_range, Some(section_start..v5.len()));
        assert_eq!(indexed.move_q.as_ref(), Some(&move_q));
        assert_eq!(
            deserialize_selfplay_chunk_with_move_q(&v5).unwrap(),
            SazSelfplayChunk { games, move_q: Some(move_q) }
        );
    }

    #[test]
    fn move_q_roundtrips_bitmap_boundaries_and_all_missing() {
        for (position_count, bitmap_len) in [(0, 0), (1, 1), (7, 1), (8, 1), (9, 2)] {
            let mut game = fixture();
            game.positions.resize(position_count, game.positions[0].clone());
            let games = vec![game];
            let section_start = serialize_selfplay_chunk(&games).unwrap().len();
            for has_record in [false, true] {
                if has_record && position_count == 0 {
                    continue;
                }
                let mut move_q = vec![vec![None; position_count]];
                if has_record {
                    move_q[0][position_count - 1] = Some(move_q_fixture());
                }
                let bytes = serialize_selfplay_chunk_with_move_q(&games, &move_q).unwrap();
                let mut cursor = section_start;
                let section_len = read_u32(&bytes, &mut cursor);
                assert_eq!(section_len, 4 + bitmap_len + if has_record { 18 } else { 0 });
                assert_eq!(bytes[4], 5);
                assert_eq!(
                    deserialize_selfplay_chunk_with_move_q(&bytes).unwrap(),
                    SazSelfplayChunk { games: games.clone(), move_q: Some(move_q) }
                );
            }
        }
        let bytes = serialize_selfplay_chunk_with_move_q(&[], &[]).unwrap();
        assert_eq!(&bytes[HEADER_LEN..], &[4, 0, 0, 0, 0, 0, 0, 0]);
        assert_eq!(
            deserialize_selfplay_chunk_with_move_q(&bytes).unwrap(),
            SazSelfplayChunk { games: vec![], move_q: Some(vec![]) }
        );
    }

    #[test]
    fn move_q_preserves_negative_zero_and_maximum_policy_index() {
        let mut game = fixture();
        let policy = &mut game.positions[0].policy;
        policy[0].prior = u16::MAX;
        policy[0].raw_prior = u16::MAX;
        policy[1].prior = 0;
        policy[1].raw_prior = 0;
        policy.resize(65_536, policy[1].clone());
        let record = SazSelfplayMoveQ {
            best_index: u16::MAX,
            best_q: -0.0,
            played_q: -0.0,
            best_draw: -0.0,
            best_moves_left: -0.0,
        };
        let bytes = serialize_selfplay_chunk_with_move_q(&[game], &[vec![Some(record)]]).unwrap();
        let decoded = deserialize_selfplay_chunk_with_move_q(&bytes).unwrap();
        let actual = decoded.move_q.unwrap()[0][0].unwrap();
        assert_eq!(actual.best_index, u16::MAX);
        assert_eq!(actual.values().map(f32::to_bits), [0x8000_0000; 4]);
    }

    #[test]
    fn move_q_decode_checks_outer_bounds_before_section_contents() {
        let game = fixture();
        let section_start = serialize_selfplay_chunk(std::slice::from_ref(&game)).unwrap().len();
        let bytes =
            serialize_selfplay_chunk_with_move_q(&[game], &[vec![Some(move_q_fixture())]]).unwrap();
        for len in 0..bytes.len() {
            assert_chunk_error(&bytes[..len], SazSelfplayError::Truncated.into());
        }
        let mut trailing = bytes.clone();
        trailing.push(0);
        trailing[section_start + 8] = 0xff;
        assert_chunk_error(&trailing, SazSelfplayError::TrailingBytes.into());

        let mut huge_section = bytes.clone();
        huge_section[section_start..section_start + 4].copy_from_slice(&u32::MAX.to_le_bytes());
        assert_chunk_error(&huge_section, SazSelfplayError::Truncated.into());

        for (index, value, error) in [
            (0, b'X', SazSelfplayError::InvalidMagic),
            (4, 6, SazSelfplayError::UnsupportedVersion(6)),
            (5, 1, SazSelfplayError::UnsupportedFlags(1)),
            (HEADER_LEN + 33, 255, SazSelfplayError::InvalidTerminationReason(255)),
        ] {
            let mut corrupt = bytes.clone();
            corrupt[index] = value;
            assert_chunk_error(&corrupt[..section_start], error.into());
        }
    }

    #[test]
    fn move_q_decode_rejects_invalid_section_layout_and_index() {
        use SazSelfplayChunkError::{
            InvalidMoveQSectionLength, MoveQBestIndexOutOfRange, MoveQPositionCountMismatch,
            NonZeroMoveQPadding,
        };

        let game = fixture();
        let section_start = serialize_selfplay_chunk(std::slice::from_ref(&game)).unwrap().len();
        let mut bytes =
            serialize_selfplay_chunk_with_move_q(&[game], &[vec![Some(move_q_fixture())]]).unwrap();
        let bitmap = section_start + 8;
        let records = bitmap + 1;
        for len in [0u32, 3, 4, 5, 22] {
            let mut short = bytes[..section_start + 4 + len as usize].to_vec();
            short[section_start..section_start + 4].copy_from_slice(&len.to_le_bytes());
            assert_chunk_error(&short, InvalidMoveQSectionLength);
        }
        let mut long = bytes.clone();
        long.push(0);
        long[section_start..section_start + 4].copy_from_slice(&24u32.to_le_bytes());
        assert_chunk_error(&long, InvalidMoveQSectionLength);
        let mut wrong_count = bytes.clone();
        wrong_count[section_start + 4..bitmap].copy_from_slice(&u32::MAX.to_le_bytes());
        wrong_count[bitmap] = 0x80;
        assert_chunk_error(&wrong_count, MoveQPositionCountMismatch);
        let mut bad_padding = bytes.clone();
        bad_padding[bitmap] = 0x80;
        assert_chunk_error(&bad_padding, NonZeroMoveQPadding);
        bytes[records..records + 2].copy_from_slice(&2u16.to_le_bytes());
        assert_chunk_error(&bytes, MoveQBestIndexOutOfRange);
    }

    #[test]
    fn move_q_writer_rejects_shape_and_index_mismatches() {
        use SazSelfplayChunkError::{MoveQBestIndexOutOfRange, MoveQPositionCountMismatch};

        let games = [fixture()];
        for move_q in [vec![], vec![vec![], vec![]], vec![vec![]], vec![vec![None; 2]]] {
            assert_eq!(
                serialize_selfplay_chunk_with_move_q(&games, &move_q),
                Err(MoveQPositionCountMismatch)
            );
        }
        let record = SazSelfplayMoveQ { best_index: 2, ..move_q_fixture() };
        assert_eq!(
            serialize_selfplay_chunk_with_move_q(&games, &[vec![Some(record)]]),
            Err(MoveQBestIndexOutOfRange)
        );
    }

    #[test]
    fn move_q_reader_and_writer_reject_every_non_finite_field() {
        use SazSelfplayChunkError::NonFiniteMoveQValue;

        let games = [fixture()];
        let record = move_q_fixture();
        let bytes = serialize_selfplay_chunk_with_move_q(&games, &[vec![Some(record)]]).unwrap();
        let values_start = bytes.len() - 16;
        for value in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            for field in 0..4 {
                let mut values = record.values();
                values[field] = value;
                let [best_q, played_q, best_draw, best_moves_left] = values;
                let invalid =
                    SazSelfplayMoveQ { best_q, played_q, best_draw, best_moves_left, ..record };
                assert_eq!(
                    serialize_selfplay_chunk_with_move_q(&games, &[vec![Some(invalid)]]),
                    Err(NonFiniteMoveQValue)
                );
                let mut corrupt = bytes.clone();
                let offset = values_start + field * 4;
                corrupt[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
                assert_chunk_error(&corrupt, NonFiniteMoveQValue);
            }
        }
    }

    #[test]
    fn selfplay_roundtrip_preserves_try_rule_results() {
        for result in [GameResult::BlackWinByTryRule, GameResult::WhiteWinByTryRule] {
            let mut game = fixture();
            game.game_result = result;
            let bytes = serialize_selfplay_chunk(std::slice::from_ref(&game)).unwrap();
            assert_eq!(deserialize_selfplay_chunk(&bytes).unwrap(), vec![game]);
        }
    }

    #[test]
    fn indexed_decode_preserves_exact_game_payload_ranges() {
        let games = [fixture(), fixture()];
        let bytes = serialize_selfplay_chunk(&games).unwrap();
        let indexed = deserialize_selfplay_chunk_indexed(&bytes).unwrap();
        assert_eq!(indexed.len(), 2);
        assert_eq!(indexed[0].game, games[0]);
        assert_eq!(indexed[1].game, games[1]);
        assert_eq!(indexed[0].payload_range.start, HEADER_LEN);
        assert_eq!(indexed[0].payload_range.end, indexed[1].payload_range.start);
        assert_eq!(indexed[1].payload_range.end, bytes.len());
        assert!(!bytes[indexed[0].payload_range.clone()].is_empty());
    }

    #[test]
    fn raw_policy_is_a_distribution_in_its_own_right() {
        // raw_prior は prior とは独立に合計が TOTAL でなければならない。片方だけが
        // 正しい payload を通すと、noise 前後の比較が静かに壊れる。
        let mut game = fixture();
        game.positions[0].policy[0].raw_prior += 1;
        assert_eq!(
            serialize_selfplay_chunk(&[game.clone()]),
            Err(SazSelfplayError::InvalidDistributionSum)
        );

        // prior 側だけを崩した場合も同じく拒否される。
        let mut game = fixture();
        game.positions[0].policy[0].prior += 1;
        assert_eq!(
            serialize_selfplay_chunk(&[game]),
            Err(SazSelfplayError::InvalidDistributionSum)
        );
    }

    #[test]
    fn raw_wdl_is_validated_like_the_search_aggregated_one() {
        let mut game = fixture();
        game.positions[0].raw_wdl.win += 1;
        assert_eq!(
            serialize_selfplay_chunk(&[game]),
            Err(SazSelfplayError::InvalidDistributionSum)
        );
    }

    #[test]
    fn raw_and_search_policy_stay_distinguishable_through_a_roundtrip() {
        // 両者が同じ値だと「noise 前後で不変」を主張する試験が偽陽性になる。
        let mut game = fixture();
        let entries = game.positions[0].policy.len();
        assert!(entries >= 2, "fixture must have room to skew one entry against another");
        game.positions[0].policy[0].prior += 1;
        game.positions[0].policy[1].prior -= 1;

        let bytes = serialize_selfplay_chunk(std::slice::from_ref(&game)).unwrap();
        let decoded = deserialize_selfplay_chunk(&bytes).unwrap();
        let position = &decoded[0].positions[0];
        assert_ne!(position.policy[0].prior, position.policy[0].raw_prior);
        assert_eq!(position.policy[0].raw_prior, game.positions[0].policy[0].raw_prior);
        assert_eq!(decoded, vec![game]);
    }

    #[test]
    fn selfplay_roundtrip_preserves_zero_and_max_cumulative_visits() {
        let mut game = fixture();
        game.positions[0].policy[0].visits = 0;
        game.positions[0].policy[1].visits = u32::MAX;
        let bytes = serialize_selfplay_chunk(std::slice::from_ref(&game)).unwrap();
        assert_eq!(bytes[4], 4);
        assert_eq!(deserialize_selfplay_chunk(&bytes).unwrap(), vec![game]);
    }

    #[test]
    fn a_version_two_chunk_is_refused_rather_than_misread() {
        // version 2 は policy entry に訪問数を 2 つ持つ。version 4 として読み違えない。
        let mut bytes = serialize_selfplay_chunk(&[fixture()]).unwrap();
        bytes[4] = 2;
        assert_eq!(
            deserialize_selfplay_chunk(&bytes),
            Err(SazSelfplayError::UnsupportedVersion(2))
        );
    }

    #[test]
    fn a_version_three_chunk_is_refused() {
        // version 3 は payload layout が同一で、終了理由の定義域だけが狭い。
        // 読めてしまうと同じ値が別の意味を持つため、header で拒否する。
        let mut bytes = serialize_selfplay_chunk(&[fixture()]).unwrap();
        bytes[4] = 3;
        assert_eq!(
            deserialize_selfplay_chunk(&bytes),
            Err(SazSelfplayError::UnsupportedVersion(3))
        );
    }

    #[test]
    fn selfplay_roundtrips_adjudicated_termination() {
        for (result, reason) in [
            (GameResult::BlackWin, SazTerminationReason::Resignation),
            (GameResult::WhiteWin, SazTerminationReason::Adjudication),
            (GameResult::DrawByAdjudication, SazTerminationReason::Adjudication),
        ] {
            let mut game = fixture();
            game.game_result = result;
            game.termination_reason = reason;
            let bytes = serialize_selfplay_chunk(std::slice::from_ref(&game)).unwrap();
            assert_eq!(deserialize_selfplay_chunk(&bytes).unwrap(), vec![game]);
        }
    }

    #[test]
    fn selfplay_rejects_unknown_termination_reason() {
        let mut bytes = serialize_selfplay_chunk(&[fixture()]).unwrap();
        bytes[HEADER_LEN + 32 + 1] = 10;
        assert_eq!(
            deserialize_selfplay_chunk(&bytes),
            Err(SazSelfplayError::InvalidTerminationReason(10))
        );
    }

    #[test]
    fn selfplay_rejects_every_truncated_prefix_without_panicking() {
        let bytes = serialize_selfplay_chunk(&[fixture()]).unwrap();
        for end in 0..bytes.len() {
            assert!(deserialize_selfplay_chunk(&bytes[..end]).is_err(), "accepted prefix {end}");
        }
    }

    #[test]
    fn selfplay_rejects_unknown_header_flags_and_mate_tag() {
        let mut bytes = serialize_selfplay_chunk(&[fixture()]).unwrap();
        bytes[5] = 1;
        assert_eq!(deserialize_selfplay_chunk(&bytes), Err(SazSelfplayError::UnsupportedFlags(1)));

        bytes[5] = 0;
        let position_start = HEADER_LEN + 32 + 3 + 1;
        let mate_tag = position_start + POSITION_FIXED_LEN - 1;
        bytes[mate_tag] = 2;
        assert_eq!(deserialize_selfplay_chunk(&bytes), Err(SazSelfplayError::InvalidMateTag(2)));
    }

    /// u32 累積をラップさせて偽の合計 65535 を作る prior 列を返す。
    ///
    /// 真の合計は `2^32 + 65535`。1 件あたり u16 上限 65535 なので、これを満たす
    /// 最小 entry 数が 65539 件になる。
    fn wrapping_priors() -> Vec<u16> {
        const TARGET: u64 = (1 << 32) + SazWdl::TOTAL as u64;
        const COUNT: usize = 65_539;

        let mut priors = Vec::with_capacity(COUNT);
        let mut remaining = TARGET;
        for index in 0..COUNT {
            let headroom = (COUNT - index - 1) as u64 * u64::from(u16::MAX);
            let prior = remaining.saturating_sub(headroom).min(u64::from(u16::MAX)) as u16;
            remaining -= u64::from(prior);
            priors.push(prior);
        }
        assert_eq!(remaining, 0);
        assert_eq!(priors.iter().map(|&p| u64::from(p)).sum::<u64>(), TARGET);
        priors
    }

    /// policy prior 列だけを差し替えた 1 局面 1 ゲームの chunk を組み立てる。
    ///
    /// 不正な合計は serializer が弾くため、decoder の検証には手組みの payload が要る。
    fn chunk_with_priors(priors: &[u16]) -> Vec<u8> {
        let mut payload = Vec::new();
        payload.extend_from_slice(&hirate_position().to_packed_sfen().data);
        payload.push(GameResult::DrawByMaxPlies as u8);
        payload.push(SazTerminationReason::MaxGamePlies as u8);
        payload.push(entering_king_rule_to_u8(EnteringKingRule::Point27));
        encode_uleb128_u32(1, &mut payload);

        payload.extend_from_slice(&Move::from_usi("7g7f").unwrap().raw().to_le_bytes());
        // version 4 は root / outcome / raw の 3 本の WDL を持つ。
        for _ in 0..3 {
            payload.extend_from_slice(&0u16.to_le_bytes());
            payload.extend_from_slice(&u16::MAX.to_le_bytes());
            payload.extend_from_slice(&0u16.to_le_bytes());
        }
        payload.extend_from_slice(&0u16.to_le_bytes());
        payload.extend_from_slice(&0u16.to_le_bytes());
        payload.extend_from_slice(&1u16.to_le_bytes());
        payload.extend_from_slice(&800u32.to_le_bytes());
        payload.extend_from_slice(&1000u16.to_le_bytes());
        payload.push(0);
        payload.push(0);

        encode_uleb128_u32(u32::try_from(priors.len()).unwrap(), &mut payload);
        for (index, &prior) in priors.iter().enumerate() {
            payload.extend_from_slice(&Move::from_usi("7g7f").unwrap().raw().to_le_bytes());
            payload.extend_from_slice(&prior.to_le_bytes());
            // raw_prior は prior と独立に検証されるので、prior 側の検証だけを見るために
            // raw 側は常に合計ちょうど 65535 の正当な分布にしておく。
            let raw_prior = if index == 0 { u16::MAX } else { 0 };
            payload.extend_from_slice(&raw_prior.to_le_bytes());
            encode_uleb128_u32(0, &mut payload);
            payload.push(SazOutcomeBound::Loss as u8);
            payload.push(SazOutcomeBound::Win as u8);
        }

        let mut bytes = Vec::with_capacity(HEADER_LEN + payload.len());
        bytes.extend_from_slice(&SAZPACK_SELFPLAY_MAGIC);
        bytes.push(SAZPACK_SELFPLAY_VERSION);
        bytes.push(0);
        bytes.extend_from_slice(&u32::try_from(payload.len()).unwrap().to_le_bytes());
        bytes.extend_from_slice(&payload);
        bytes
    }

    /// 手組み payload が正当なら通ることを先に固定する。これが無いと、layout がずれて
    /// prior 累積へ到達しなくなっても、別経路の同じ error 値で拒否の test が緑のまま通る。
    #[test]
    fn chunk_with_priors_builds_a_decodable_chunk() {
        let bytes = chunk_with_priors(&[u16::MAX]);
        let games = deserialize_selfplay_chunk(&bytes).expect("valid hand-built chunk");
        assert_eq!(games.len(), 1);
        assert_eq!(games[0].positions[0].policy.len(), 1);
    }

    #[test]
    fn selfplay_rejects_prior_sum_that_wraps_u32() {
        let bytes = chunk_with_priors(&wrapping_priors());
        assert_eq!(
            deserialize_selfplay_chunk(&bytes),
            Err(SazSelfplayError::InvalidDistributionSum)
        );
    }

    #[test]
    fn selfplay_serializer_rejects_prior_sum_that_wraps_u32() {
        let mut game = fixture();
        game.positions[0].policy = wrapping_priors()
            .into_iter()
            .map(|prior| SazSelfplayPolicyEntry {
                mv: Move::from_usi("7g7f").unwrap(),
                prior,
                raw_prior: prior,
                visits: 0,
                lower: SazOutcomeBound::Loss,
                upper: SazOutcomeBound::Win,
            })
            .collect();
        assert_eq!(
            serialize_selfplay_chunk(&[game]),
            Err(SazSelfplayError::InvalidDistributionSum)
        );
    }

    #[test]
    fn selfplay_rejects_prior_sum_above_total() {
        let bytes = chunk_with_priors(&[u16::MAX, 1]);
        assert_eq!(
            deserialize_selfplay_chunk(&bytes),
            Err(SazSelfplayError::InvalidDistributionSum)
        );
    }
}
