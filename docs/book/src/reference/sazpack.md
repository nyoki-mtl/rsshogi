# sazpack フォーマット仕様（SAZ2 v4）

`sazpack`（マジック `SAZ2`、版番号 `4`）は、AlphaZero 系のモンテカルロ木探索（MCTS）の自己対局を保存するバイナリ形式である。
1 チャンクに複数局を格納できる。
各対局には開始局面と終局情報を、各着手局面には勝ち、引き分け、負けの分布（WDL）、ネットワークの出力、候補手ごとの探索統計を記録する。

reader は version `4` のチャンクだけを受理する。
異なる版のデータを利用する際は、ヘッダとペイロードの仕様を確認して変換するか、生成元から再生成する。
終局理由の意味が生成元で失われている場合、版番号を変更するだけでは復元できない。

## 1. ワイヤーレイアウト仕様

`sazpack` チャンクは、10 バイトの固定長チャンクヘッダと、連続配置された対局レコード列（`SazSelfplayGame*`）で構成される。
固定幅のマルチバイト整数はすべてリトルエンディアン（LE）であり、要素数と訪問回数には可変長整数 ULEB128（`u32` 上限）を使用する。

```text
Chunk = ChunkHeader (10 bytes) + SazSelfplayGame*
```

### チャンクヘッダ（10 バイト）

| オフセット | サイズ | エンコーディング | フィールド名 | 内容と検証規則 |
| :--- | :--- | :--- | :--- | :--- |
| `0x00` | 4B | `[u8; 4]` | `magic` | `b"SAZ2"` 固定。不一致時は `SazSelfplayError::InvalidMagic`。 |
| `0x04` | 1B | `u8` | `version` | `4` 固定。`4` 以外の値は `SazSelfplayError::UnsupportedVersion(version)`。v3 以前のチャンクは読み替えずに拒否する。 |
| `0x05` | 1B | `u8` | `flags` | `0` 固定。`0` 以外の値は `SazSelfplayError::UnsupportedFlags(flags)`。 |
| `0x06` | 4B | `u32` LE | `payload_len` | ヘッダ直後に続くペイロード全体のバイト長。ファイル長が `10 + payload_len` より短い場合は `Truncated`、長い場合は `TrailingBytes`。 |

### 対局レコードのワイヤーレイアウト（`SazSelfplayGame` / `SazGame`）

チャンクペイロード内では、以下の順序で 1 局分のデータが直列化される。

| 順序 | サイズ | エンコーディング | フィールド名 | 内容と有効値 |
| :--- | :--- | :--- | :--- | :--- |
| 1 | 32B | `[u8; 32]` | `stem_packed_sfen` | 対局開始局面の 32 バイト `PackedSfen`。codec はバイト列を保持し、局面としての妥当性は検証しない。 |
| 2 | 1B | `u8` | `game_result` | 対局結果 `GameResult` の数値表現（未定義値は `InvalidGameResult`）。 |
| 3 | 1B | `u8` | `termination_reason` | 終局理由 `SazTerminationReason`（`0`：合法手なし、`1`：千日手引分、`2`：連続王手の千日手勝ち、`3`：連続王手の千日手負け、`4`：優等局面、`5`：劣等局面、`6`：入玉宣言、`7`：最大手数到達、`8`：投了、`9`：裁定）。`10` 以上は `InvalidTerminationReason`。<br>`8` と `9` の終局局面には合法手が残る。`8` は敗者側が投了した終局であり、評価値の閾値で手番側（最後に記録された局面の手番）の負けを確定させる自己対局の打ち切りを含む。`9` は投了を伴わない宣言であり、引き分けを宣言した場合の `game_result` は `DrawByAdjudication` になる。 |
| 4 | 1B | `u8` | `entering_king_rule` | 入玉宣言ルール `EnteringKingRule`（`0`：`None`、`1`：`Point24`、`2`：`Point24Handicap`、`3`：`Point27`、`4`：`Point27Handicap`、`5`：`TryRule`、`6`：`Unset`）。`7` 以上は `InvalidEnteringKingRule`。 |
| 5 | `1..=5` B | ULEB128 (`u32`) | `position_count` | この対局に含まれる局面レコードの個数 `P`。 |
| 6 | 可変長 | `SazSelfplayPosition * P` | `positions` | `P` 個の局面レコードを順に連続格納する。 |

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
| 14 | 可変長 | `SazSelfplayPolicyEntry * M` | `policy` | `M` 個の候補手 policy エントリを連続格納する。 |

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

## 2. 検証不変条件（Validation Invariants）

`serialize_chunk`（書き出し）と `deserialize_chunk`（読み込み）の双方で、以下の不変条件が厳密に検証される。

1. **WDL 分布の総和**：各局面の `root_wdl`、`outcome_wdl`、`raw_wdl` は、いずれも `u32::from(win) + u32::from(draw) + u32::from(loss) == 65535`（`SazWdl::TOTAL`）を満たさなければならない。不一致の場合は `SazSelfplayError::InvalidDistributionSum` を返す。
2. **事前確率の総和**：各局面の `prior` と `raw_prior` の合計は、それぞれ `65535` でなければならない。候補手が 0 件の場合は `InvalidDistributionSum` を返す。
3. **列挙値とタグの境界**：未知の `GameResult`、`SazTerminationReason`（`> 9`）、`EnteringKingRule`（`> 6`）、`SazOutcomeBound`（`> 2`）、および `mate_tag`（`0` または `1` 以外）はすべてデコード時に拒否される。

局面の妥当性、着手の合法性、候補手の重複、`lower <= upper`、終局結果と終局理由の整合性は codec の検証対象に含まれない。
例えば `DrawByAdjudication` と `Resignation` の組み合わせも読み書きできるため、生成側で整合性を確認する。
終局理由の表にある条件はデータの意味を定める契約であり、codec が盤面を再生して判定するものではない。

## 3. コード例

### Python

Python では `rsshogi.sazpack` サブモジュールで `SazWdl`、`SazPolicyEntry`、`SazPosition`、`SazGame` と読み書き関数を公開している。

```python
from rsshogi.core import Board
from rsshogi.record import GameResult
from rsshogi.sazpack import (
    SazGame,
    SazPolicyEntry,
    SazPosition,
    SazWdl,
    decode_sazpack,
    decode_sazpack_file,
    write_sazpack,
    write_sazpack_file,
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

# バイト列およびファイルへの書き出しとデコード
chunk_bytes = write_sazpack([game])
decoded_games = decode_sazpack(chunk_bytes)

write_sazpack_file("selfplay.sazpack", [game])
loaded_games = decode_sazpack_file("selfplay.sazpack")
```

### Rust

Rust では `serialize_chunk` / `deserialize_chunk` に加え、チャンク内における各対局のバイト範囲（`Range<usize>`）を同時に取得できる `deserialize_chunk_indexed` を提供している。

```rust
use rsshogi::records::formats::sazpack::{
    IndexedSazSelfplayGame, SazGame, deserialize_chunk, deserialize_chunk_indexed, serialize_chunk,
};

let bytes = serialize_chunk(&games)?;
let decoded: Vec<SazGame> = deserialize_chunk(&bytes)?;

// チャンク内の各対局が占める payload バイト範囲を取得する
let indexed: Vec<IndexedSazSelfplayGame> = deserialize_chunk_indexed(&bytes)?;
for item in &indexed {
    let slice = &bytes[item.payload_range.clone()];
    println!("game positions={}, byte_len={}", item.game.positions.len(), slice.len());
}
```

## 関連項目

- [学習用バイナリ仕様（HCP / HCPE / PackedSfen / PSV / PACK）](formats/training-binaries.md)
- [sbinpack フォーマット仕様](sbinpack.md)
- [Policy ラベルの設計と変換](../internals/types/policy-labels.md)
