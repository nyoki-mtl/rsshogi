# sazpack フォーマット仕様（SAZ2 v4 / v5）

`sazpack`（マジック `SAZ2`、版番号 `4` または `5`）は、AlphaZero 系のモンテカルロ木探索（MCTS）の自己対局を保存するバイナリ形式である。
1 チャンクに複数局を格納できる。
各対局には開始局面と終局情報を、各着手局面には勝ち、引き分け、負けの分布（WDL）、ネットワークの出力、候補手ごとの探索統計を記録する。

- **version `4`**：対局データのみを格納する（着手 Q 未採取）。
- **version `5`**：version `4` とバイト単位で同一の対局データ末尾に、局面ごとの着手 Q セクション（`MoveQSection`）を付加する。全局面が欠測の場合や局面数 0 の場合も version `5` として表現し、未採取（version `4`）と区別する。

v3 以前のチャンクは読み替えずに拒否する。
Rust の既存 `deserialize_chunk` / `deserialize_chunk_indexed` は互換性維持のため version `4` のみを受理し、version `4` / `5` の両方を扱う場合は `deserialize_chunk_with_move_q` / `deserialize_chunk_indexed_with_move_q` を使う。
Python の `decode_sazpack` / `decode_sazpack_file` は version `4` と `5` の両方を受理し（v5 の着手 Q セクションも検証した上で対局一覧のみを返す）、着手 Q を取得する場合は `decode_sazpack_with_move_q` / `decode_sazpack_file_with_move_q` を使う。

## 1. ワイヤーレイアウト仕様

`sazpack` チャンクは、10 バイトの固定長チャンクヘッダと、連続配置された対局レコード列（`SazSelfplayGame*`）、および version `5` のみ末尾の `MoveQSection` で構成される。
固定幅のマルチバイト整数および IEEE 754 `f32` はすべてリトルエンディアン（LE）であり、要素数と訪問回数には可変長整数 ULEB128（`u32` 上限）を使用する。

```text
Chunk(v4) = ChunkHeader (10 bytes, version=4) + SazSelfplayGame* (payload_len bytes)
Chunk(v5) = ChunkHeader (10 bytes, version=5) + SazSelfplayGame* (payload_len bytes) + MoveQSection
```

`Chunk(v5)` の対局ペイロード部 `input[10..10 + payload_len]` は、同じ対局列を `Chunk(v4)` で直列化した `input[10..]` とバイト単位で完全に一致する。

### チャンクヘッダ（10 バイト）

| オフセット | サイズ | エンコーディング | フィールド名 | 内容と検証規則 |
| :--- | :--- | :--- | :--- | :--- |
| `0x00` | 4B | `[u8; 4]` | `magic` | `b"SAZ2"` 固定。不一致時は `SazSelfplayError::InvalidMagic`。 |
| `0x04` | 1B | `u8` | `version` | `4`（着手 Q なし）または `5`（着手 Q セクション必須）。それ以外は `SazSelfplayError::UnsupportedVersion(version)`。v3 以前は拒否する。 |
| `0x05` | 1B | `u8` | `flags` | `0` 固定（v4 / v5 共通）。`0` 以外の値は `SazSelfplayError::UnsupportedFlags(flags)`。 |
| `0x06` | 4B | `u32` LE | `payload_len` | ヘッダ直後に続く**対局ペイロード部のみ**のバイト長 `L`。v4 ではファイル長が `10 + L` より短い場合は `Truncated`、長い場合は `TrailingBytes`。v5 では `10 + L` の直後から `MoveQSection` が始まる。 |

### 対局レコードのワイヤーレイアウト（`SazSelfplayGame` / `SazGame`）

チャンクペイロード内では、以下の順序で 1 局分のデータが直列化される。

| 順序 | サイズ | エンコーディング | フィールド名 | 内容と有効値 |
| :--- | :--- | :--- | :--- | :--- |
| 1 | 32B | `[u8; 32]` | `stem_packed_sfen` | 対局開始局面の 32 バイト `PackedSfen`。codec はバイト列を保持し、局面としての妥当性は検証しない。 |
| 2 | 1B | `u8` | `game_result` | 対局結果 `GameResult` の数値表現（未定義値は `InvalidGameResult`）。 |
| 3 | 1B | `u8` | `termination_reason` | 終局理由 `SazTerminationReason`（`0`：合法手なし、`1`：千日手引分、`2`：連続王手の千日手勝ち、`3`：連続王手の千日手負け、`4`：優等局面、`5`：劣等局面、`6`：入玉宣言、`7`：最大手数到達、`8`：投了、`9`：裁定）。`10` 以上は `InvalidTerminationReason`。<br>`8` と `9` の終局局面には合法手が残る。`8` は敗者側が投了した終局であり、評価値の閾値で手番側（最後に記録された局面の手番）の負けを確定させる自己対局の打ち切りを含む。`9` は投了を伴わない宣言であり、引き分けを宣言した場合の `game_result` は `DrawByAdjudication` になる。 |
| 4 | 1B | `u8` | `entering_king_rule` | 入玉宣言ルール `EnteringKingRule`（`0`：`None`、`1`：`Point24`、`2`：`Point24Handicap`、`3`：`Point27`、`4`：`Point27Handicap`、`5`：`TryRule`、`6`：`Unset`）。`7` 以上は `InvalidEnteringKingRule`。 |
| 5 | `1..=5` B | ULEB128 (`u32`) | `position_count` | この対局に含まれる局面レコードの個数 `P_g`。 |
| 6 | 可変長 | `SazSelfplayPosition * P_g` | `positions` | `P_g` 個の局面レコードを順に連続格納する。 |

### 局面レコードのワイヤーレイアウト（`SazSelfplayPosition` / `SazPosition`）

各局面レコードは、34 バイト（`mate` が `Some` の場合は 36 バイト）の固定順序ヘッダに続けて、ULEB128 の `policy_count` と可変長の `policy` エントリ列を配置する。

| 順序 | サイズ | エンコーディング | フィールド名 | 内容と量子化スケール |
| :--- | :--- | :--- | :--- | :--- |
| 1 | 2B | `u16` LE | `played` | この局面で実際に選択された 16-bit 指し手（`Move::raw()`）。 |
| 2 | 6B | `u16` LE × 3 | `root_wdl` | MCTS 探索後の root 集約 WDL（`win`, `draw`, `loss` の順）。3 要素の合計は厳密に `65535`。 |
| 3 | 6B | `u16` LE × 3 | `outcome_wdl` | 終局結果から確定した教師 WDL（`win`, `draw`, `loss` の順、手番視点）。合計は厳密に `65535`。 |
| 4 | 6B | `u16` LE × 3 | `raw_wdl` | 探索を通す前にネットワークが出力した WDL（`win`, `draw`, `loss` の順）。合計は厳密に `65535`。 |
| 5 | 2B | `u16` LE | `raw_mate` | ネットワークの mate head が出力した詰み確率（`u16 / 65535` 量子化）。 |
| 6 | 2B | `u16` LE | `raw_moves_left` | ネットワークの moves-left head の予測残り手数（`手数 * 32` の固定小数点数、分解能 `1/32` 手）。 |
| 7 | 2B | `u16` LE | `plies_left` | 実際の対局終了までの残り手数。 |
| 8 | 4B | `u32` LE | `requested_visits` | この局面で要求された探索シミュレーション回数。 |
| 9 | 2B | `u16` LE | `target_weight_milli` | 学習時のサンプル重み（千分率、`1000` = 重み `1.0`）。 |
| 10 | 1B | `u8` | `exploration_flags` | 探索設定やノイズ有無を表すビットフラグ。 |
| 11 | 1B | `u8` | `mate_tag` | 証明詰み手数 `mate` の有無タグ（`0`：`None`、`1`：`Some`）。`0` と `1` 以外は `InvalidMateTag`。 |
| 12 | 0B または 2B | `i16` LE（条件付き） | `mate_value` | `mate_tag == 1` のときのみ存在する 2 バイト符号付き詰み手数。`mate_tag == 0` のときは 0 バイト。 |
| 13 | `1..=5` B | ULEB128 (`u32`) | `policy_count` | 後続する `policy` エントリの個数 `M`。 |
| 14 | 可変長 | `SazSelfplayPolicyEntry * M` | `policy` | `M` 個の候補手 policy エントリを連続格納する。codec は並び順を保存・復元する。 |

### Policy エントリのワイヤーレイアウト（`SazSelfplayPolicyEntry` / `SazPolicyEntry`）

各候補手（最小 9 バイト）は以下の順序で直列化される。

| 順序 | サイズ | エンコーディング | フィールド名 | 内容と検証規則 |
| :--- | :--- | :--- | :--- | :--- |
| 1 | 2B | `u16` LE | `mv` | 16-bit 指し手（`Move::raw()`）。学習時には手番と合わせて `CompactMoveLabel`（`0..1496`）または `MoveLabel`（`0..2187`）へ変換して利用できる。 |
| 2 | 2B | `u16` LE | `prior` | 探索が実際に使用した事前確率（Dirichlet ノイズ等適用後、量子化値 `0..=65535`）。 |
| 3 | 2B | `u16` LE | `raw_prior` | ネットワークが出力したそのままの事前確率（量子化値 `0..=65535`）。 |
| 4 | `1..=5` B | ULEB128 (`u32`) | `visits` | 探索終了時に root がこの候補手へ保持していた累積訪問回数（ツリー再利用による引き継ぎ分を含む）。 |
| 5 | 1B | `u8` | `lower` | 探索で証明された勝敗下限 `SazOutcomeBound`（`0`：`Loss`、`1`：`Draw`、`2`：`Win`）。`3` 以上は `InvalidOutcomeBound`。 |
| 6 | 1B | `u8` | `upper` | 探索で証明された勝敗上限 `SazOutcomeBound`（`0`：`Loss`、`1`：`Draw`、`2`：`Win`）。`3` 以上は `InvalidOutcomeBound`。 |

### 着手 Q セクションのワイヤーレイアウト（`MoveQSection`、version `5` 必須）

`version == 5` のとき、対局ペイロード直後（オフセット `10 + payload_len`）に配置する。
全対局の局面を対局順・局面順に平坦化した総局面数を `P`、観測値を持つ局面数を `K` とする。

| 順序 | サイズ | エンコーディング | フィールド名 | 内容と検証規則 |
| :--- | :--- | :--- | :--- | :--- |
| 1 | 4B | `u32` LE | `section_len` | この 4 バイトを除くセクション本体長。厳密に `4 + ceil(P / 8) + 18 * K` と一致し、かつ `10 + payload_len + 4 + section_len == input.len()` を満たす必要がある。 |
| 2 | 4B | `u32` LE | `position_count` | 対局ペイロード内の総局面数 `P`。不一致時は `MoveQPositionCountMismatch`。 |
| 3 | `ceil(P / 8)` B | ビット列（LSB-first） | `present_bits` | 全体通し番号 `i` の局面に観測値があるとき `present_bits[i / 8] & (1 << (i % 8)) != 0`。`P % 8 != 0` の最終バイトの上位余剰ビットは `0` 固定（非 0 は `NonZeroMoveQPadding`）。 |
| 4 | `18 * K` B | `MoveQRecord * K`（AoS） | `records` | `present_bits` が `1` の局面に対応する 18 バイトのレコードを昇順に格納する。 |

各 `MoveQRecord`（18 バイト固定）のレイアウト：

| 順序 | サイズ | エンコーディング | フィールド名 | 内容と検証規則 |
| :--- | :--- | :--- | :--- | :--- |
| 1 | 2B | `u16` LE | `best_index` | 温度なしの選択規則で選ぶ最善手の、対応局面の `policy` 配列における 0 始まり添字。`usize::from(best_index) < policy.len()` 必須（範囲外は `MoveQBestIndexOutOfRange`）。 |
| 2 | 4B | `f32` LE | `best_q` | 最善手の着手直前の探索 Q（根の手番視点の勝率−敗率）。有限値必須。 |
| 3 | 4B | `f32` LE | `played_q` | 実際に指した手の着手直前の探索 Q（根の手番視点の勝率−敗率）。有限値必須。 |
| 4 | 4B | `f32` LE | `best_draw` | 最善手の引き分け確率（旧 JSON サイドカーの `best_d` に対応）。有限値必須。 |
| 5 | 4B | `f32` LE | `best_moves_left` | 最善手を含めた残り手数の探索推定（手数単位の `f32`、旧 JSON サイドカーの `best_m` に対応）。`raw_moves_left` の `手数 * 32` 固定小数とは別物。有限値必須。 |

- `P == 0`（0 局または全局が空局面）でも v5 として表現可能（`section_len = 4`, `position_count = 0`, `present_bits = []`, `records = []`）。
- `K == 0`（採取ありだが全局面欠測）も v5 のまま保持し、v4 へ縮めない。
- `-0.0` は IEEE 754 のビット表現のまま保存・復元する。

## 2. 検証不変条件（Validation Invariants）

書き出しと読み込みの双方で、以下の不変条件が厳密に検証される。

1. **WDL 分布の総和**：各局面の `root_wdl`、`outcome_wdl`、`raw_wdl` は、いずれも `u32::from(win) + u32::from(draw) + u32::from(loss) == 65535`（`SazWdl::TOTAL`）を満たさなければならない。不一致の場合は `SazSelfplayError::InvalidDistributionSum` を返す。
2. **事前確率の総和**：各局面の `prior` と `raw_prior` の合計は、それぞれ `65535` でなければならない。候補手が 0 件の場合は `InvalidDistributionSum` を返す。
3. **列挙値とタグの境界**：未知の `GameResult`、`SazTerminationReason`（`> 9`）、`EnteringKingRule`（`> 6`）、`SazOutcomeBound`（`> 2`）、および `mate_tag`（`0` または `1` 以外）はすべてデコード時に拒否される。
4. **v5 着手 Q セクションの構造と値**：
   - `10 + payload_len + 4 + section_len` が入力長と一致すること（不足は `Truncated`、超過は `TrailingBytes`）。
   - `position_count` が対局列の総局面数 `P` と一致すること（`MoveQPositionCountMismatch`）。
   - `section_len == 4 + ceil(P / 8) + 18 * K` を満たすこと（`InvalidMoveQSectionLength`）。
   - `present_bits` の余剰上位ビットがすべて `0` であること（`NonZeroMoveQPadding`）。
   - すべての有効レコードで `usize::from(best_index) < policy.len()`（`MoveQBestIndexOutOfRange`）かつ 4 つの `f32` がすべて有限値（`NonFiniteMoveQValue`）であること。

局面の妥当性、着手の合法性、候補手の重複、`lower <= upper`、終局結果と終局理由の整合性、および着手 Q の値域（`Q ∈ [-1, 1]`、`best_draw ∈ [0, 1]`、`best_moves_left >= 1`、`abs(best_q) + best_draw <= 1`）や未訪問・投了最終行の欠測規則は codec の検証対象に含まれない。
下流で `policy` 配列を並べ替える場合は、対応する `best_index` も同時に更新する責任を負う。

## 3. コード例

### Python

Python では `rsshogi.sazpack` サブモジュールで `SazWdl`、`SazPolicyEntry`、`SazPosition`、`SazGame`、`SazMoveQ`、`SazChunk` と読み書き関数を公開している。

```python
from rsshogi.core import Board
from rsshogi.record import GameResult
from rsshogi.sazpack import (
    SazGame,
    SazMoveQ,
    SazPolicyEntry,
    SazPosition,
    SazWdl,
    decode_sazpack,
    decode_sazpack_file,
    decode_sazpack_with_move_q,
    write_sazpack,
    write_sazpack_file,
    write_sazpack_with_move_q,
)

board = Board()
wdl = SazWdl(win=30000, draw=5535, loss=30000)  # 合計 65535
outcome = SazWdl(win=65535, draw=0, loss=0)

pos = SazPosition(
    played="7g7f",
    root_wdl=wdl,
    outcome_wdl=outcome,
    raw_wdl=wdl,
    raw_mate=0,
    raw_moves_left=3200,  # 100.0 手 (100 * 32)
    plies_left=1,
    requested_visits=800,
    target_weight_milli=1000,
    exploration_flags=1,
    policy=[
        SazPolicyEntry(mv="7g7f", prior=40000, raw_prior=40000, visits=500, lower=0, upper=2),
        SazPolicyEntry(mv="2g2f", prior=25535, raw_prior=25535, visits=300, lower=0, upper=2),
    ],
    mate=None,
)

game = SazGame(
    stem=board.to_sfen(),
    game_result=GameResult.BLACK_WIN,
    termination_reason=8,  # 後手が次の手番で投了
    entering_king_rule=3,  # Point27
    positions=[pos],
)

# v4（着手 Q なし）の書き出しとデコード
v4_bytes = write_sazpack([game])
v4_chunk = decode_sazpack_with_move_q(v4_bytes)
assert v4_chunk.move_q is None

# v5（着手 Q 付き）の書き出しとデコード
mq = SazMoveQ(best_index=0, best_q=0.25, played_q=0.25, best_draw=0.05, best_moves_left=82.5)
v5_bytes = write_sazpack_with_move_q([game], [[mq]])
v5_chunk = decode_sazpack_with_move_q(v5_bytes)
assert v5_chunk.move_q is not None
assert v5_chunk.move_q[0][0].best_index == 0

# 既存 decode_sazpack も v4/v5 の双方を受理する（v5 の着手 Q は検証のうえ破棄）
decoded_games = decode_sazpack(v5_bytes)

write_sazpack_file("selfplay.sazpack", [game])
loaded_games = decode_sazpack_file("selfplay.sazpack")
```

### Rust

Rust では v4 用の `serialize_chunk` / `deserialize_chunk` / `deserialize_chunk_indexed` に加え、v5 書き出しおよび v4/v5 両読込用の `serialize_chunk_with_move_q` / `deserialize_chunk_with_move_q` / `deserialize_chunk_indexed_with_move_q` を提供している。

```rust
use rsshogi::records::formats::sazpack::{
    IndexedSazChunk, SazChunk, SazGame, SazMoveQ, deserialize_chunk_indexed_with_move_q,
    deserialize_chunk_with_move_q, serialize_chunk, serialize_chunk_with_move_q,
};

// v4 書き出し
let v4_bytes = serialize_chunk(&games)?;

// v5 書き出し（着手 Q 付き）
let v5_bytes = serialize_chunk_with_move_q(&games, &move_q)?;

// v4 / v5 両対応デコード
let chunk: SazChunk = deserialize_chunk_with_move_q(&v5_bytes)?;
let indexed: IndexedSazChunk = deserialize_chunk_indexed_with_move_q(&v5_bytes)?;
for item in &indexed.games {
    let slice = &v5_bytes[item.payload_range.clone()];
    println!("game positions={}, byte_len={}", item.game.positions.len(), slice.len());
}
if let Some(range) = &indexed.move_q_range {
    println!("move_q section bytes={}", range.len());
}
```

## 関連項目

- [学習用バイナリ仕様（HCP / HCPE / PackedSfen / PSV / PACK）](formats/training-binaries.md)
- [sbinpack フォーマット仕様](sbinpack.md)
- [Policy ラベルの設計と変換](../internals/types/policy-labels.md)
